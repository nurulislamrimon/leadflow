use std::path::Path;

use leadflow_core::{
    Actor, Error, SqlitePool,
    crm::{
        self, BulkChange, Entity, ListQuery,
        activities::{self, ActivityInput},
        companies::{self, Company, CompanyInput},
        contacts::{self, Contact, ContactInput},
        csv_io,
        deals::{self, Deal, DealInput, StageInput},
        leads::{self, Lead, LeadInput},
        lookups, overview,
    },
    db, settings,
};
use tempfile::TempDir;

const USER: Actor = Actor::User;

async fn setup() -> (TempDir, SqlitePool) {
    let dir = tempfile::tempdir().unwrap();
    let pool = db::open(&dir.path().join("test.db")).await.unwrap();
    (dir, pool)
}

async fn company(pool: &SqlitePool, name: &str, website: Option<&str>) -> String {
    let input = CompanyInput { name: name.into(), website: website.map(Into::into), ..Default::default() };
    companies::save(&mut pool.acquire().await.unwrap(), &USER, None, &input).await.unwrap()
}

async fn contact(pool: &SqlitePool, name: &str, email: &str, company_id: Option<&str>) -> String {
    let input = ContactInput {
        name: name.into(),
        email: Some(email.into()),
        company_id: company_id.map(Into::into),
        ..Default::default()
    };
    contacts::save(&mut pool.acquire().await.unwrap(), &USER, None, &input).await.unwrap()
}

async fn deal(pool: &SqlitePool, input: DealInput) -> String {
    let input = DealInput { currency: "USD".into(), ..input };
    deals::save(&mut pool.acquire().await.unwrap(), &USER, None, &input).await.unwrap()
}

async fn count(pool: &SqlitePool, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(pool).await.unwrap()
}

#[tokio::test]
async fn data_survives_reopening_and_newer_databases_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");
    let pool = db::open(&path).await.unwrap();
    company(&pool, "Acme", None).await;
    pool.close().await;

    let pool = db::open(&path).await.unwrap();
    assert_eq!(count(&pool, "SELECT count(*) FROM companies").await, 1);
    assert_eq!(count(&pool, "PRAGMA foreign_keys").await, 1);
    sqlx::query("UPDATE _sqlx_migrations SET version = 9999 WHERE version = 2").execute(&pool).await.unwrap();
    pool.close().await;
    assert!(matches!(db::open(&path).await, Err(Error::Validation(_))));
}

#[tokio::test]
async fn upgrading_backs_up_the_old_database_first() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");
    // Rebuild a database that stopped at version 1.
    let pool = db::open(&path).await.unwrap();
    pool.close().await;
    std::fs::remove_file(&path).unwrap();
    let url = format!("sqlite://{}?mode=rwc", path.display());
    let old = SqlitePool::connect(&url).await.unwrap();
    let mut v1 = sqlx::migrate::Migrator::new(Path::new("migrations")).await.unwrap();
    v1.migrations.to_mut().retain(|m| m.version == 1);
    v1.run(&old).await.unwrap();
    sqlx::query("UPDATE settings SET workspace_name = 'Kept'").execute(&old).await.unwrap();
    old.close().await;

    let pool = db::open(&path).await.unwrap();
    assert_eq!(settings::get(&pool).await.unwrap().workspace_name, "Kept");
    assert_eq!(count(&pool, "SELECT count(*) FROM pipeline_stages").await, 10);
    assert!(dir.path().join("backups/before-upgrade-from-v1.db").exists());
}

#[tokio::test]
async fn settings_are_validated_and_saved() {
    let (_dir, pool) = setup().await;
    let mut s = settings::get(&pool).await.unwrap();
    s.theme = "neon".into();
    assert!(settings::update(&pool, &USER, s.clone()).await.is_err());
    s.theme = "dark".into();
    s.default_currency = "eur".into();
    assert_eq!(settings::update(&pool, &USER, s).await.unwrap().default_currency, "EUR");
}

#[tokio::test]
async fn audit_log_is_append_only() {
    let (_dir, pool) = setup().await;
    let id = company(&pool, "Acme", None).await;
    let logged: String = sqlx::query_scalar("SELECT entity_id FROM audit_logs WHERE action = 'company.created'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(logged, id);
    assert!(sqlx::query("DELETE FROM audit_logs").execute(&pool).await.is_err());
    assert!(sqlx::query("UPDATE audit_logs SET action = 'x'").execute(&pool).await.is_err());
}

#[tokio::test]
async fn list_searches_sorts_filters_and_pages() {
    let (_dir, pool) = setup().await;
    let acme = company(&pool, "Acme 100%", None).await;
    for i in 0..5 {
        contact(&pool, &format!("Person {i}"), &format!("p{i}@acme.com"), Some(&acme)).await;
    }
    contact(&pool, "Zoe", "zoe@other.com", None).await;

    let find = |search: &str| ListQuery { search: search.into(), ..Default::default() };
    assert_eq!(crm::list::<Contact>(&pool, &find("person acme")).await.unwrap().total, 5);
    assert_eq!(crm::list::<Contact>(&pool, &find("0%")).await.unwrap().total, 5); // via the company name
    assert_eq!(crm::list::<Contact>(&pool, &find("%o%")).await.unwrap().total, 0); // % is literal
    assert_eq!(crm::list::<Contact>(&pool, &find("' OR 1=1 --")).await.unwrap().total, 0);

    let q = ListQuery { sort: Some("name".into()), desc: true, limit: Some(2), offset: 1, ..Default::default() };
    let page = crm::list::<Contact>(&pool, &q).await.unwrap();
    assert_eq!(page.total, 6);
    assert_eq!(page.items.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Person 4", "Person 3"]);
    assert_eq!(page.items[0].company_name.as_deref(), Some("Acme 100%"));

    let bad = ListQuery { sort: Some("name; DROP TABLE contacts".into()), ..Default::default() };
    assert!(matches!(crm::list::<Contact>(&pool, &bad).await, Err(Error::Validation(_))));

    let q = ListQuery { sort: Some("contact_count".into()), desc: true, ..Default::default() };
    assert_eq!(crm::list::<Company>(&pool, &q).await.unwrap().items[0].contact_count, 5);
}

#[tokio::test]
async fn saving_validates_input_and_missing_records() {
    let (_dir, pool) = setup().await;
    let mut conn = pool.acquire().await.unwrap();
    let bad = ContactInput { name: "A".into(), email: Some("nope".into()), ..Default::default() };
    let mut tx = db::write_tx(&pool).await.unwrap();
    assert!(matches!(contacts::save(&mut tx, &USER, None, &bad).await, Err(Error::Validation(_))));
    drop(tx);
    let ok = ContactInput { name: "A".into(), ..Default::default() };
    assert!(matches!(contacts::save(&mut conn, &USER, Some("missing"), &ok).await, Err(Error::NotFound(_))));
    let orphan = ContactInput { name: "A".into(), company_id: Some("missing".into()), ..Default::default() };
    let mut tx = db::write_tx(&pool).await.unwrap();
    assert!(matches!(contacts::save(&mut tx, &USER, None, &orphan).await, Err(Error::Conflict(_))));
    drop(tx);
    assert_eq!(count(&pool, "SELECT count(*) FROM contacts").await, 0);
}

#[tokio::test]
async fn duplicates_are_found_by_website_and_email() {
    let (_dir, pool) = setup().await;
    company(&pool, "Acme", Some("https://www.acme.com/about")).await;
    company(&pool, "Acme Inc", Some("acme.com")).await;
    company(&pool, "Other", Some("other.com")).await;
    contact(&pool, "Ann", "ann@acme.com", None).await;
    contact(&pool, "Ann B", "ANN@acme.com", None).await;
    let q = ListQuery { duplicates: true, ..Default::default() };
    assert_eq!(crm::list::<Company>(&pool, &q).await.unwrap().total, 2);
    assert_eq!(crm::list::<Contact>(&pool, &q).await.unwrap().total, 2);
    assert_eq!(crm::list::<Lead>(&pool, &q).await.unwrap().total, 0);
    assert_eq!(crm::list::<Deal>(&pool, &q).await.unwrap().total, 0);
}

#[tokio::test]
async fn tags_and_custom_fields_are_saved_filtered_and_cleaned_up() {
    let (_dir, pool) = setup().await;
    lookups::create_custom_field(&pool, &USER, Entity::Company, "Revenue", "number").await.unwrap();
    let field = lookups::custom_fields(&pool).await.unwrap().remove(0).id;
    let input = |value: &str| -> CompanyInput {
        serde_json::from_value(
            serde_json::json!({ "name": "Acme", "tags": ["VIP", "vip"], "custom": { (field.clone()): value } }),
        )
        .unwrap()
    };
    let mut tx = db::write_tx(&pool).await.unwrap();
    assert!(companies::save(&mut tx, &USER, None, &input("lots")).await.is_err());
    drop(tx);
    let mut conn = pool.acquire().await.unwrap();
    let id = companies::save(&mut conn, &USER, None, &input("42")).await.unwrap();
    assert_eq!(crm::get::<Company>(&pool, &id).await.unwrap().tags.0, ["VIP"]);
    assert_eq!(lookups::custom_values(&pool, &id).await.unwrap()[&field], "42");

    // Leaving tags out keeps them.
    let rename = CompanyInput { name: "Acme 2".into(), ..Default::default() };
    companies::save(&mut conn, &USER, Some(&id), &rename).await.unwrap();
    drop(conn);
    let tag = lookups::tags(&pool).await.unwrap().remove(0).id;
    let q = ListQuery { tag_id: Some(tag), ..Default::default() };
    assert_eq!(crm::list::<Company>(&pool, &q).await.unwrap().items[0].name, "Acme 2");

    crm::bulk(&pool, &USER, Entity::Company, &[id], &BulkChange::Delete).await.unwrap();
    assert_eq!(count(&pool, "SELECT count(*) FROM custom_field_values").await, 0);
}

#[tokio::test]
async fn deleting_a_company_keeps_its_people_and_deals() {
    let (_dir, pool) = setup().await;
    let acme = company(&pool, "Acme", None).await;
    let ann = contact(&pool, "Ann", "ann@acme.com", Some(&acme)).await;
    let d = deal(&pool, DealInput { name: "Site".into(), company_id: Some(acme.clone()), ..Default::default() }).await;
    crm::bulk(&pool, &USER, Entity::Company, &[acme], &BulkChange::Delete).await.unwrap();
    assert_eq!(crm::get::<Contact>(&pool, &ann).await.unwrap().company_id, None);
    assert_eq!(crm::get::<Deal>(&pool, &d).await.unwrap().company_id, None);
}

#[tokio::test]
async fn bulk_changes_are_all_or_nothing() {
    let (_dir, pool) = setup().await;
    let d = deal(&pool, DealInput { name: "One".into(), ..Default::default() }).await;
    let ids = [d.clone(), "missing".into()];
    assert!(crm::bulk(&pool, &USER, Entity::Deal, &ids, &BulkChange::Stage("won".into())).await.is_err());
    assert_eq!(crm::get::<Deal>(&pool, &d).await.unwrap().stage_id, "new-lead");
    let change = BulkChange::Status("active".into());
    assert!(crm::bulk(&pool, &USER, Entity::Deal, &[d], &change).await.is_err());
}

#[tokio::test]
async fn deal_moves_are_tracked() {
    let (_dir, pool) = setup().await;
    let lead_input = LeadInput { name: "Prospect".into(), ..Default::default() };
    let lead = leads::save(&mut pool.acquire().await.unwrap(), &USER, None, &lead_input).await.unwrap();
    let ann = contact(&pool, "Ann", "ann@acme.com", None).await;
    let id = deal(
        &pool,
        DealInput {
            name: "Site".into(),
            value_minor: 123_456,
            lead_id: Some(lead.clone()),
            contact_ids: vec![ann],
            ..Default::default()
        },
    )
    .await;
    assert_eq!(crm::get::<Lead>(&pool, &lead).await.unwrap().status, "converted");
    let d = crm::get::<Deal>(&pool, &id).await.unwrap();
    assert_eq!((d.probability, d.contacts.0[0].name.as_str(), d.closed_at), (5, "Ann", None));

    let ids = [id.clone()];
    crm::bulk(&pool, &USER, Entity::Deal, &ids, &BulkChange::Stage("won".into())).await.unwrap();
    crm::bulk(&pool, &USER, Entity::Deal, &ids, &BulkChange::Stage("won".into())).await.unwrap();
    let d = crm::get::<Deal>(&pool, &id).await.unwrap();
    assert_eq!(d.probability, 100);
    assert!(d.closed_at.is_some());
    assert_eq!(count(&pool, "SELECT count(*) FROM deal_stage_changes").await, 2); // created, won once

    crm::bulk(&pool, &USER, Entity::Deal, &ids, &BulkChange::Stage("replied".into())).await.unwrap();
    assert!(crm::get::<Deal>(&pool, &id).await.unwrap().closed_at.is_none());
    let o = overview::overview(&pool).await.unwrap();
    assert_eq!((o.counts.open_deals, o.pipeline[0].value_minor), (1, 123_456));
}

#[tokio::test]
async fn stages_in_use_cannot_be_removed() {
    let (_dir, pool) = setup().await;
    deal(&pool, DealInput { name: "One".into(), stage_id: Some("replied".into()), ..Default::default() }).await;
    let stage = |id: Option<&str>, name: &str, kind: &str| StageInput {
        id: id.map(Into::into),
        name: name.into(),
        kind: kind.into(),
        probability: 10,
    };
    let without = [stage(None, "Start", "open"), stage(Some("won"), "Won", "won"), stage(Some("lost"), "Lost", "lost")];
    assert!(matches!(deals::save_stages(&pool, &USER, &without).await, Err(Error::Conflict(_))));
    assert_eq!(deals::stages(&pool).await.unwrap().len(), 10); // rolled back
    assert!(deals::save_stages(&pool, &USER, &without[..1]).await.is_err()); // needs won and lost

    let with = [
        stage(Some("replied"), "Answered", "open"),
        stage(Some("won"), "Won", "won"),
        stage(Some("lost"), "Lost", "lost"),
    ];
    let saved = deals::save_stages(&pool, &USER, &with).await.unwrap();
    assert_eq!(saved.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Answered", "Won", "Lost"]);
}

#[tokio::test]
async fn activities_and_tasks() {
    let (_dir, pool) = setup().await;
    let input = LeadInput { name: "Prospect".into(), ..Default::default() };
    let lead = leads::save(&mut pool.acquire().await.unwrap(), &USER, None, &input).await.unwrap();
    let add = |kind: &str, due: Option<&str>| ActivityInput {
        entity: Entity::Lead,
        record_id: lead.clone(),
        kind: kind.into(),
        body: "Text".into(),
        due_at: due.map(Into::into),
    };
    activities::add(&pool, &USER, &add("task", Some("2026-05-01"))).await.unwrap();
    activities::add(&pool, &USER, &add("call", None)).await.unwrap();
    assert!(activities::add(&pool, &USER, &add("system", None)).await.is_err());
    assert!(crm::get::<Lead>(&pool, &lead).await.unwrap().last_interaction_at.is_some());
    assert_eq!(activities::timeline(&pool, Entity::Lead, &lead, 50).await.unwrap().len(), 2);
    let task = activities::open_tasks(&pool, 10).await.unwrap().remove(0);
    assert_eq!((task.record_name.as_str(), task.entity.as_str()), ("Prospect", "lead"));
    activities::set_task_done(&pool, &task.id, true).await.unwrap();
    assert!(activities::open_tasks(&pool, 10).await.unwrap().is_empty());
}

#[tokio::test]
async fn attachments_are_copied_and_removed_with_their_record() {
    let (dir, pool) = setup().await;
    let store = dir.path().join("attachments");
    let source = dir.path().join("brief.txt");
    std::fs::write(&source, "hello").unwrap();
    let acme = company(&pool, "Acme", None).await;
    activities::attach(&pool, &USER, &store, Entity::Company, &acme, &source).await.unwrap();
    assert!(activities::attach(&pool, &USER, &store, Entity::Company, "missing", &source).await.is_err());
    let stored = activities::attachments(&pool, Entity::Company, &acme).await.unwrap();
    assert_eq!((stored[0].file_name.as_str(), stored[0].size_bytes), ("brief.txt", 5));
    assert_eq!(std::fs::read_dir(&store).unwrap().count(), 1); // the failed one was cleaned up

    let (_, files) = crm::bulk(&pool, &USER, Entity::Company, &[acme], &BulkChange::Delete).await.unwrap();
    activities::remove_files(&store, &files).await;
    assert_eq!(std::fs::read_dir(&store).unwrap().count(), 0);
}

#[tokio::test]
async fn csv_import_reports_problems_and_round_trips() {
    let (dir, pool) = setup().await;
    let file = dir.path().join("in.csv");
    std::fs::write(
        &file,
        "\u{feff}First Name;Last Name;Email;Company;Phone;Shoe size\n\
         Ann;Lee;ann@acme.com;Acme;+1 555 0100;40\n\
         Bob;Ray;not-an-email;Newco;;\n\
         Ann;Again;ANN@acme.com;Acme;;\n\
         ;;;;;\n\
         =cmd();;x@y.co;acme;;\n",
    )
    .unwrap();
    let preview = csv_io::preview(Entity::Contact, &file).unwrap();
    assert_eq!(preview.mapping[5], None);
    let mapping: Vec<_> = preview.mapping.iter().map(|m| m.map(str::to_owned)).collect();
    let report = csv_io::import(&pool, &USER, Entity::Contact, &file, &mapping, true).await.unwrap();
    assert_eq!((report.created, report.duplicates, report.failed), (2, 1, 1), "{:?}", report.errors);
    assert!(report.errors[0].starts_with("Row 3:"), "{:?}", report.errors);
    // Newco came from the failed row, so it must not exist.
    assert_eq!(count(&pool, "SELECT count(*) FROM companies").await, 1);
    assert_eq!(count(&pool, "SELECT count(*) FROM leads").await, 2);

    let out = dir.path().join("out.csv");
    let n = csv_io::export::<Contact>(&pool, &USER, &ListQuery::default(), &out).await.unwrap();
    let text = std::fs::read_to_string(&out).unwrap();
    assert_eq!(n, 2);
    assert!(text.contains("'=cmd()") && text.contains("+1 555 0100"), "{text}");
    assert!(csv_io::import(&pool, &USER, Entity::Contact, &file, &[Some("id".into())], false).await.is_err());
}

#[tokio::test]
async fn search_and_segments() {
    let (_dir, pool) = setup().await;
    company(&pool, "Acme", None).await;
    contact(&pool, "Ann", "ann@acme.com", None).await;
    assert_eq!(overview::search(&pool, "acme").await.unwrap().len(), 2);
    assert!(overview::search(&pool, " ").await.unwrap().is_empty());
    lookups::save_segment(&pool, Entity::Contact, "Mine", "{\"search\":\"a\"}").await.unwrap();
    lookups::save_segment(&pool, Entity::Contact, "mine", "{}").await.unwrap();
    let saved = lookups::segments(&pool, Entity::Contact).await.unwrap();
    assert_eq!((saved.len(), saved[0].filter.as_str()), (1, "{}"));
    assert!(lookups::save_segment(&pool, Entity::Contact, "Bad", "not json").await.is_err());
}
