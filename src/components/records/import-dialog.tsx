import { useState } from "react";
import { Choice } from "@/components/choice";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { api, type CsvPreview, type CsvReport, type Entity } from "@/lib/api";
import { label } from "@/lib/format";
import { useAction } from "@/lib/hooks";
import { records } from "@/lib/records";

export function ImportDialog({ entity, preview, onClose }: { entity: Entity; preview: CsvPreview; onClose: () => void }) {
  const [mapping, setMapping] = useState(preview.mapping);
  const [createLeads, setCreateLeads] = useState(false);
  const [report, setReport] = useState<CsvReport | null>(null);
  const run = useAction(() => api.importCsv(entity, mapping, createLeads));
  const { plural } = records[entity];

  return (
    <Dialog open onOpenChange={(open) => !open && !run.isPending && onClose()}>
      <DialogContent className="max-h-[85vh] overflow-y-auto sm:max-w-2xl">
        <DialogHeader>
          <DialogTitle>{report ? "Import finished" : `Import ${plural}`}</DialogTitle>
          <DialogDescription>
            {report
              ? `${report.created} created, ${report.duplicates} skipped as duplicates, ${report.failed} not valid.`
              : "Match each column to a field. Existing records are skipped, never overwritten."}
          </DialogDescription>
        </DialogHeader>
        {report ? (
          report.errors.length > 0 && (
            <ul className="selectable max-h-64 space-y-1 overflow-y-auto rounded-md border p-3">
              {report.errors.map((e) => (
                <li key={e}>{e}</li>
              ))}
              {report.failed > report.errors.length && <li>And {report.failed - report.errors.length} more.</li>}
            </ul>
          )
        ) : (
          <>
            <table className="w-full text-left">
              <thead className="text-xs text-muted-foreground">
                <tr>
                  <th className="pb-2 font-medium">Column</th>
                  <th className="pb-2 font-medium">Example</th>
                  <th className="pb-2 font-medium">Field</th>
                </tr>
              </thead>
              <tbody>
                {preview.headers.map((header, i) => (
                  <tr key={`${i}-${header}`} className="border-t">
                    <td className="max-w-44 truncate py-1.5 pr-3">{header || `Column ${i + 1}`}</td>
                    <td className="max-w-52 truncate pr-3 text-muted-foreground">
                      {preview.rows.map((r) => r[i]).find(Boolean) ?? ""}
                    </td>
                    <td className="w-44">
                      <Choice
                        label={`Field for ${header || `column ${i + 1}`}`}
                        none="Do not import"
                        className="w-full"
                        value={mapping[i] ?? null}
                        options={preview.fields
                          .filter((f) => f === mapping[i] || !mapping.includes(f))
                          .map((f) => ({ value: f, label: label(f) }))}
                        onChange={(field) => setMapping(mapping.map((m, j) => (j === i ? field : m)))}
                      />
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
            {entity === "contact" && (
              <label className="flex items-center gap-2">
                <Checkbox checked={createLeads} onCheckedChange={(v) => setCreateLeads(v === true)} />
                Also create a lead for each new contact
              </label>
            )}
          </>
        )}
        <DialogFooter>
          {report ? (
            <Button size="sm" onClick={onClose}>
              Done
            </Button>
          ) : (
            <>
              <Button size="sm" variant="outline" disabled={run.isPending} onClick={onClose}>
                Cancel
              </Button>
              <Button
                size="sm"
                disabled={run.isPending || mapping.every((m) => m === null)}
                onClick={() => run.mutate(undefined, { onSuccess: setReport })}
              >
                {run.isPending ? "Importing" : "Import"}
              </Button>
            </>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
