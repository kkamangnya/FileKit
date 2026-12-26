import { useState } from "react";
import { Combine, Scissors } from "lucide-react";

import { WorkspaceGrid } from "@/components/layout/WorkspaceGrid";
import { useFileConfirmation } from "@/components/ui/FileConfirmation";
import { Badge } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/Card";
import { Input, Label, Select } from "@/components/ui/Form";
import { OutputDirectoryField } from "@/features/files/OutputDirectoryField";
import { useI18n } from "@/lib/i18n";
import { mergePdfs, optimizePdfs, splitPdf } from "@/lib/tauri";
import { useFileKit } from "@/stores/fileKitStore";
import type { PdfMergeOptions, PdfSplitOptions } from "@/types";

export function PdfToolsPage() {
  const { selectedFiles, outputDirectory, createJob, completeJob, failJob, addLog } = useFileKit();
  const { t } = useI18n();
  const confirmAction = useFileConfirmation();
  const [outputName, setOutputName] = useState("merged.pdf");
  const [splitMode, setSplitMode] = useState<PdfSplitOptions["splitMode"]>("pages");
  const [pageRanges, setPageRanges] = useState("1-3");
  const [overwrite, setOverwrite] = useState(false);

  const canSplit = selectedFiles.length === 1 && selectedFiles[0].extension === "pdf";
  const canMerge = selectedFiles.length > 0 && selectedFiles.every((file) =>
    !file.isDirectory && ["pdf", "png", "jpg", "jpeg", "webp", "bmp", "tiff", "tif"].includes(file.extension));

  const runMerge = async () => {
    if (overwrite && !(await confirmAction("compress.confirmOverwriteOutput"))) return;
    const jobId = createJob(t("pdf.jobMerge"));
    const options: PdfMergeOptions = { outputDir: outputDirectory, outputName, overwrite };
    try {
      const result = await mergePdfs(
        selectedFiles.map((file) => file.path),
        options,
        jobId,
      );
      completeJob(jobId, result);
    } catch (error) {
      failJob(jobId, error);
    }
  };

  const optimize = async () => {
    const jobId = createJob(t("pdf.optimize"));
    try {
      completeJob(jobId, await optimizePdfs(selectedFiles.map((file) => file.path), outputDirectory, jobId));
    } catch (error) {
      failJob(jobId, error);
    }
  };

  const runSplit = async () => {
    if (!canSplit) {
      addLog("warning", t("pdf.selectBeforeSplit"));
      return;
    }

    if (overwrite && !(await confirmAction("compress.confirmOverwriteOutput"))) return;
    const jobId = createJob(t("pdf.jobSplit"));
    const options: PdfSplitOptions = {
      outputDir: outputDirectory,
      splitMode,
      pageRanges: pageRanges
        .split(",")
        .map((range) => range.trim())
        .filter(Boolean),
      overwrite,
    };
    try {
      const result = await splitPdf(selectedFiles[0].path, options, jobId);
      completeJob(jobId, result);
    } catch (error) {
      failJob(jobId, error);
    }
  };

  return (
    <WorkspaceGrid
      options={
        <Card>
          <CardHeader className="flex flex-row items-center justify-between gap-3">
            <CardTitle>{t("pdf.tools")}</CardTitle>
            <Badge tone="green">{t("common.mvpReady")}</Badge>
          </CardHeader>
          <CardContent className="space-y-4">
            <p className="text-sm leading-relaxed text-muted-foreground">{t("pdf.hint")}</p>
            <OutputDirectoryField />
            <div className="space-y-2">
              <Label htmlFor="pdf-name">{t("pdf.mergeName")}</Label>
              <Input id="pdf-name" value={outputName} onChange={(event) => setOutputName(event.target.value)} />
            </div>
            <div className="grid grid-cols-2 gap-3">
              <div className="space-y-2">
                <Label htmlFor="split-mode">{t("pdf.splitMode")}</Label>
                <Select
                  id="split-mode" value={splitMode}
                  onChange={(event) => setSplitMode(event.target.value as PdfSplitOptions["splitMode"])}
                >
                  <option value="pages">{t("pdf.everyPage")}</option>
                  <option value="ranges">{t("pdf.ranges")}</option>
                </Select>
              </div>
              <div className="space-y-2">
                <Label htmlFor="pdf-ranges">{t("pdf.pageRanges")}</Label>
                <Input id="pdf-ranges" disabled={splitMode !== "ranges"} value={pageRanges} onChange={(event) => setPageRanges(event.target.value)} />
              </div>
            </div>
            <p className="text-xs text-muted-foreground">{t("pdf.splitHint")}</p>
            <label className="flex items-center gap-2 rounded-md border border-border bg-secondary px-3 py-2 text-sm">
              <input
                type="checkbox"
                checked={overwrite}
                onChange={(event) => setOverwrite(event.target.checked)}
              />
              {t("pdf.allowOverwrite")}
            </label>
            <div className="grid grid-cols-2 gap-3">
              <Button variant="primary" onClick={runMerge} disabled={!canMerge}>
                <Combine className="h-4 w-4" aria-hidden />
                {t("pdf.merge")}
              </Button>
              <Button variant="secondary" onClick={runSplit} disabled={!canSplit}>
                <Scissors className="h-4 w-4" aria-hidden />
                {t("pdf.split")}
              </Button>
            </div>
            <div className="space-y-2 border-t border-border pt-3">
              <Button className="w-full" onClick={optimize}
                disabled={!selectedFiles.length || !selectedFiles.every((file) => file.extension === "pdf" && !file.isDirectory)}>
                {t("pdf.optimize")}
              </Button>
              <p className="text-xs text-muted-foreground">{t("pdf.optimizeHint")}</p>
            </div>
          </CardContent>
        </Card>
      }
    />
  );
}
