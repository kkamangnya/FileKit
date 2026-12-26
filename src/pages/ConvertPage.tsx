import { ArrowRightLeft } from "lucide-react";
import { useEffect, useState } from "react";

import { WorkspaceGrid } from "@/components/layout/WorkspaceGrid";
import { Button } from "@/components/ui/Button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/Card";
import { Label, Select } from "@/components/ui/Form";
import { OutputDirectoryField } from "@/features/files/OutputDirectoryField";
import { useI18n } from "@/lib/i18n";
import { convertDocuments, officeAvailable } from "@/lib/tauri";
import { useFileKit } from "@/stores/fileKitStore";

export function ConvertPage() {
  const { selectedFiles, outputDirectory, setActivePage, createJob, completeJob, failJob } = useFileKit();
  const { t } = useI18n();
  const [office, setOffice] = useState(false);
  const [busy, setBusy] = useState(false);
  const [encoding, setEncoding] = useState("utf8");
  const [mode, setMode] = useState("office-text");
  useEffect(() => { officeAvailable().then(setOffice).catch(() => setOffice(false)); }, []);
  const run = async () => {
    const job = createJob(t("convert.title"));
    setBusy(true);
    try {
      completeJob(job, await convertDocuments(selectedFiles.map((f) => f.path), mode, encoding, outputDirectory, job));
    } catch (error) { failJob(job, error); }
    finally { setBusy(false); }
  };

  return (
    <WorkspaceGrid
      options={
        <Card>
          <CardHeader><CardTitle>{t("convert.title")}</CardTitle></CardHeader>
          <CardContent className="space-y-4">
            <div className="space-y-2">
              <Label htmlFor="conversion">{t("convert.direction")}</Label>
              <Select id="conversion" value={mode} onChange={(e) => setMode(e.target.value)}>
                <option value="office-text">DOCX / PPTX / XLSX → TXT</option>
                <option value="office-pdf" disabled={!office}>DOCX / PPTX / XLSX → PDF</option>
                <option value="csv-json">CSV / TSV → JSON</option>
                <option value="json-to-yaml">JSON → YAML</option>
                <option value="yaml-to-json">YAML → JSON</option>
              </Select>
            </div>
            {mode.startsWith("office") && (
              <p className="text-xs leading-relaxed text-muted-foreground">
                {t("convert.officeHint")} {!office && t("convert.needOffice")}
              </p>
            )}
            {mode === "csv-json" && (
              <div className="space-y-2">
                <Label htmlFor="source-encoding">{t("convert.encoding")}</Label>
                <Select id="source-encoding" value={encoding} onChange={(e) => setEncoding(e.target.value)}>
                  <option value="utf8">UTF-8</option>
                  <option value="cp949">CP949</option>
                </Select>
                <p className="text-xs text-muted-foreground">{t("convert.csvHint")}</p>
              </div>
            )}
            <OutputDirectoryField />
            <p className="text-xs text-muted-foreground">{t("convert.destination")}</p>
            <Button className="w-full" variant="primary" disabled={!selectedFiles.length || busy} onClick={run}>
              <ArrowRightLeft className="h-4 w-4" aria-hidden />
              {t(busy ? "common.busy" : "nav.convert")}
            </Button>
            <div className="flex flex-wrap gap-2 border-t border-border pt-4">
              <Button size="sm" onClick={() => setActivePage("image")}>{t("image.convert")}</Button>
              <Button size="sm" onClick={() => setActivePage("pdf")}>{t("pdf.merge")}</Button>
              <Button size="sm" onClick={() => setActivePage("developer")}>{t("developer.csv")}</Button>
            </div>
          </CardContent>
        </Card>
      }
    />
  );
}
