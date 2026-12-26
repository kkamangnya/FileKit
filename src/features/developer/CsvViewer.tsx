import { useState } from "react";

import { Button } from "@/components/ui/Button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/Card";
import { Select } from "@/components/ui/Form";
import { Pagination } from "@/components/ui/Pagination";
import { useI18n } from "@/lib/i18n";
import { previewTable, type TablePreview } from "@/lib/tauri";
import { toErrorMessage } from "@/lib/utils";

export function CsvViewer({ path }: { path?: string }) {
  const { t } = useI18n();
  const [table, setTable] = useState<TablePreview>();
  const [encoding, setEncoding] = useState("utf8");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [page, setPage] = useState(0);
  const preview = async () => {
    if (!path || busy) return;
    setError("");
    setBusy(true);
    setPage(0);
    try { setTable(await previewTable(path, encoding)); }
    catch (e) { setTable(undefined); setError(toErrorMessage(e)); }
    finally { setBusy(false); }
  };
  return (
    <Card className="min-w-0">
      <CardHeader><CardTitle>{t("developer.csv")}</CardTitle></CardHeader>
      <CardContent className="space-y-3">
        <p className="text-xs text-muted-foreground">{t("developer.csvHint")}</p>
        {path && <p className="truncate text-sm" title={path}>{path}</p>}
        <div className="flex flex-wrap items-center gap-2">
          <Select aria-label={t("convert.encoding")} className="w-auto" disabled={busy}
            value={encoding} onChange={(e) => { setEncoding(e.target.value); setTable(undefined); setError(""); }}>
            <option value="utf8">UTF-8</option>
            <option value="cp949">CP949</option>
          </Select>
          <Button variant="primary" disabled={!path || busy} onClick={preview}>{t("organizer.preview")}</Button>
          {table && <Pagination page={page} pages={Math.ceil(table.rows.length / 20)} onChange={setPage} />}
        </div>
        {error && <p role="alert" className="break-all text-xs text-destructive">{error}</p>}
        {table && (
          <>
            {table.truncated && <p className="text-xs text-amber-600">{t("developer.csvLimit")}</p>}
            <div key={page} className="max-h-72 overflow-auto rounded-md border border-border">
              <table className="min-w-full whitespace-nowrap text-left text-xs">
                <thead className="sticky top-0 bg-secondary">
                  <tr>{table.headers.map((header, i) => (
                    <th key={i} className="max-w-60 truncate p-2" title={header}>
                      {header || "#" + (i + 1)} <span className="text-muted-foreground">{table.types[i]}</span>
                    </th>
                  ))}</tr>
                </thead>
                <tbody>
                  {table.rows.slice(page * 20, (page + 1) * 20).map((row, index) => (
                    <tr key={index} className="border-t border-border">
                      {table.headers.map((_, i) => <td className="max-w-60 truncate p-2" key={i} title={row[i]}>{row[i]}</td>)}
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </>
        )}
      </CardContent>
    </Card>
  );
}
