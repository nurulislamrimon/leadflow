//! CSV import for companies and contacts, and export for every record type.

use std::{collections::HashMap, path::Path};

use serde::Serialize;
use serde_json::Value;
use sqlx::SqlitePool;

use super::{Entity, Extras, ListQuery, Record, companies, contacts, leads, list};
use crate::{Actor, Error, Result, audit, db};

const MAX_IMPORT: u64 = 50 * 1024 * 1024;
const MAX_REPORTED_ERRORS: usize = 50;

#[derive(Debug, Serialize)]
pub struct Preview {
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub fields: Vec<&'static str>,
    /// Suggested field for each column, matched by header name.
    pub mapping: Vec<Option<&'static str>>,
}

#[derive(Debug, Default, Serialize)]
pub struct Report {
    pub created: usize,
    pub duplicates: usize,
    pub failed: usize,
    pub errors: Vec<String>,
}

fn fields(entity: Entity) -> Result<&'static [&'static str]> {
    match entity {
        Entity::Company => Ok(&[
            "name",
            "website",
            "industry",
            "size",
            "location",
            "description",
            "linkedin_url",
            "x_url",
            "facebook_url",
            "tags",
        ]),
        Entity::Contact => Ok(&[
            "name",
            "first_name",
            "last_name",
            "email",
            "phone",
            "job_title",
            "company",
            "linkedin_url",
            "website",
            "location",
            "source",
            "tags",
        ]),
        _ => Err(Error::invalid("Import companies or contacts. Leads can be created from imported contacts.")),
    }
}

fn guess(header: &str, fields: &[&'static str]) -> Option<&'static str> {
    let key: String = header.to_lowercase().chars().filter(char::is_ascii_alphanumeric).collect();
    let canonical = match key.as_str() {
        "fullname" | "contactname" | "contact" => "name",
        "companyname" | "organization" | "organisation" | "account" => {
            if fields.contains(&"company") {
                "company"
            } else {
                "name"
            }
        }
        "emailaddress" | "mail" => "email",
        "phonenumber" | "mobile" | "telephone" => "phone",
        "title" | "role" | "position" => "job_title",
        "linkedin" | "linkedinprofile" => "linkedin_url",
        "twitter" | "x" => "x_url",
        "facebook" => "facebook_url",
        "url" | "domain" | "companywebsite" => "website",
        "employees" | "companysize" => "size",
        "city" | "address" => "location",
        "leadsource" => "source",
        _ => return fields.iter().copied().find(|f| f.replace('_', "") == key),
    };
    fields.iter().copied().find(|f| *f == canonical)
}

fn reader(path: &Path) -> Result<csv::Reader<std::io::Cursor<Vec<u8>>>> {
    if std::fs::metadata(path)?.len() > MAX_IMPORT {
        return Err(Error::invalid("CSV files are limited to 50 MB. Split the file and import each part."));
    }
    let bytes = std::fs::read(path)?;
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").map(<[u8]>::to_vec).unwrap_or(bytes);
    if std::str::from_utf8(&bytes).is_err() {
        return Err(Error::invalid("The file is not UTF-8. In Excel, save it as \"CSV UTF-8\" and try again."));
    }
    // Excel uses semicolons in many locales.
    let first = bytes.split(|b| *b == b'\n').next().unwrap_or_default();
    let count = |d: u8| first.iter().filter(|b| **b == d).count();
    let delimiter = b"\t;,".iter().copied().max_by_key(|d| count(*d)).unwrap_or(b',');
    Ok(csv::ReaderBuilder::new().delimiter(delimiter).flexible(true).from_reader(std::io::Cursor::new(bytes)))
}

pub fn preview(entity: Entity, path: &Path) -> Result<Preview> {
    let fields = fields(entity)?;
    let mut reader = reader(path)?;
    let headers: Vec<String> = reader.headers()?.iter().map(str::to_owned).collect();
    let mut mapping: Vec<Option<&'static str>> = headers.iter().map(|h| guess(h, fields)).collect();
    // Two columns must not claim the same field; the first wins.
    for i in 0..mapping.len() {
        if mapping[i].is_some() && mapping[..i].contains(&mapping[i]) {
            mapping[i] = None;
        }
    }
    let rows = reader.records().take(5).map(|r| Ok(r?.iter().map(str::to_owned).collect())).collect::<Result<_>>()?;
    Ok(Preview { headers, rows, fields: fields.to_vec(), mapping })
}

/// Imports every valid row in one transaction. Bad rows are reported and
/// skipped; existing records are never overwritten.
pub async fn import(
    pool: &SqlitePool,
    actor: &Actor,
    entity: Entity,
    path: &Path,
    mapping: &[Option<String>],
    create_leads: bool,
) -> Result<Report> {
    let allowed = fields(entity)?;
    for field in mapping.iter().flatten() {
        if !allowed.contains(&field.as_str()) {
            return Err(Error::invalid(format!("\"{field}\" is not an importable field.")));
        }
    }
    let mut reader = reader(path)?;
    let mut report = Report::default();
    let mut tx = db::write_tx(pool).await?;
    for (index, record) in reader.records().enumerate() {
        let result = match record {
            Ok(record) => {
                let row: HashMap<&str, String> = mapping
                    .iter()
                    .zip(record.iter())
                    .filter_map(|(field, value)| Some((field.as_deref()?, unescape(value.trim()).to_owned())))
                    .filter(|(_, value)| !value.is_empty())
                    .collect();
                if row.is_empty() {
                    continue;
                }
                // A savepoint, so a row that fails half way leaves nothing behind.
                let mut row_tx = sqlx::Acquire::begin(&mut *tx).await?;
                let result = import_row(&mut row_tx, actor, entity, &row, create_leads).await;
                if matches!(result, Ok(true)) {
                    row_tx.commit().await?
                } else {
                    row_tx.rollback().await?
                }
                result
            }
            Err(error) => Err(error.into()),
        };
        match result {
            Ok(true) => report.created += 1,
            Ok(false) => report.duplicates += 1,
            Err(error @ Error::Database(_)) => return Err(error),
            Err(error) => {
                report.failed += 1;
                if report.errors.len() < MAX_REPORTED_ERRORS {
                    report.errors.push(format!("Row {}: {error}", index + 2));
                }
            }
        }
    }
    let detail = format!("{} created, {} duplicates, {} failed", report.created, report.duplicates, report.failed);
    audit::record(&mut tx, actor, &format!("{}.imported", entity.name()), None, Some(&detail)).await?;
    tx.commit().await?;
    Ok(report)
}

/// Returns false when the record already exists.
async fn import_row(
    conn: &mut sqlx::SqliteConnection,
    actor: &Actor,
    entity: Entity,
    row: &HashMap<&str, String>,
    create_leads: bool,
) -> Result<bool> {
    let get = |key: &str| row.get(key).cloned();
    let extras = Extras {
        tags: get("tags").map(|t| t.split([',', ';']).map(|t| t.trim().to_owned()).filter(|t| !t.is_empty()).collect()),
        custom: None,
    };
    if entity == Entity::Company {
        let name = get("name").ok_or_else(|| Error::invalid("Company name is required."))?;
        if companies::find_duplicate(conn, &name, row.get("website").map(String::as_str)).await?.is_some() {
            return Ok(false);
        }
        let input = companies::CompanyInput {
            name,
            website: get("website"),
            industry: get("industry"),
            size: get("size"),
            location: get("location"),
            description: get("description"),
            opportunities: None,
            linkedin_url: get("linkedin_url"),
            x_url: get("x_url"),
            facebook_url: get("facebook_url"),
            extras,
        };
        companies::save(conn, actor, None, &input).await?;
        return Ok(true);
    }

    let joined = [get("first_name"), get("last_name")].into_iter().flatten().collect::<Vec<_>>().join(" ");
    let name = get("name")
        .or(Some(joined).filter(|n| !n.is_empty()))
        .or_else(|| get("email"))
        .ok_or_else(|| Error::invalid("A name or email is required."))?;
    let company_id = match get("company") {
        Some(company) => Some(companies::find_or_create(conn, actor, &company).await?),
        None => None,
    };
    let email = get("email");
    if contacts::find_duplicate(conn, &name, email.as_deref(), company_id.as_deref()).await?.is_some() {
        return Ok(false);
    }
    let source = get("source").or_else(|| Some("CSV import".into()));
    let input = contacts::ContactInput {
        name: name.clone(),
        email,
        phone: get("phone"),
        job_title: get("job_title"),
        company_id: company_id.clone(),
        linkedin_url: get("linkedin_url"),
        website: get("website"),
        location: get("location"),
        source: source.clone(),
        status: None,
        extras,
    };
    let contact_id = contacts::save(conn, actor, None, &input).await?;
    if create_leads {
        let input = leads::LeadInput { name, contact_id: Some(contact_id), company_id, source, ..Default::default() };
        leads::save(conn, actor, None, &input).await?;
    }
    Ok(true)
}

/// Exports every record matching the filter, ignoring paging.
pub async fn export<T: Record>(pool: &SqlitePool, actor: &Actor, query: &ListQuery, path: &Path) -> Result<usize> {
    let mut query = ListQuery { limit: Some(500), offset: 0, ..query.clone() };
    let mut writer = csv::Writer::from_writer(Vec::new());
    let mut header: Option<Vec<String>> = None;
    let mut written = 0;
    loop {
        let page = list::<T>(pool, &query).await?;
        for item in &page.items {
            let Ok(Value::Object(row)) = serde_json::to_value(item) else {
                return Err(Error::invalid("A record could not be exported."));
            };
            let columns = header.get_or_insert_with(|| {
                row.keys().filter(|k| *k != "id" && !k.ends_with("_id")).cloned().collect::<Vec<_>>()
            });
            if written == 0 {
                writer.write_record(columns.iter())?;
            }
            writer.write_record(columns.iter().map(|c| cell(&row[c])))?;
            written += 1;
        }
        if page.items.len() < 500 {
            break;
        }
        query.offset += 500;
    }
    let bytes = writer.into_inner().map_err(|e| Error::Io(e.into_error()))?;
    tokio::fs::write(path, bytes).await?;
    let mut conn = pool.acquire().await?;
    let action = format!("{}.exported", T::ENTITY.name());
    audit::record(&mut conn, actor, &action, None, Some(&written.to_string())).await?;
    Ok(written)
}

fn cell(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(s) => escape(s),
        Value::Array(items) => {
            let names: Vec<_> = items.iter().filter_map(|i| i.as_str().or_else(|| i.get("name")?.as_str())).collect();
            escape(&names.join("; "))
        }
        other => other.to_string(),
    }
}

/// Spreadsheets run cells that start with these characters as formulas, and
/// prospect data comes from strangers. Phone numbers such as +1 555 0100 are safe.
fn is_formula(value: &str) -> bool {
    match value.chars().next() {
        Some('=' | '@' | '\t' | '\r') => true,
        Some('+' | '-') => !value.chars().skip(1).all(|c| c.is_ascii_digit() || " ().-".contains(c)),
        _ => false,
    }
}

fn escape(value: &str) -> String {
    if is_formula(value) { format!("'{value}") } else { value.to_owned() }
}

/// Reverses `escape`, so exporting and importing again changes nothing.
fn unescape(value: &str) -> &str {
    value.strip_prefix('\'').filter(|rest| is_formula(rest)).unwrap_or(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formulas_are_neutralised_and_restored() {
        for danger in ["=1+1", "@SUM(A1)", "+1+cmd|'/c calc'!A0", "-2+3+cmd"] {
            assert_eq!(escape(danger), format!("'{danger}"));
            assert_eq!(unescape(&escape(danger)), danger);
        }
        for safe in ["+1 (555) 010-0100", "Acme", "'quoted'"] {
            assert_eq!(escape(safe), safe);
            assert_eq!(unescape(safe), safe);
        }
    }

    #[test]
    fn headers_are_recognised() {
        let contact = fields(Entity::Contact).unwrap();
        assert_eq!(guess("E-mail Address", contact), Some("email"));
        assert_eq!(guess("First Name", contact), Some("first_name"));
        assert_eq!(guess("Company Name", contact), Some("company"));
        assert_eq!(guess("Company Name", fields(Entity::Company).unwrap()), Some("name"));
        assert_eq!(guess("Shoe size", contact), None);
    }
}
