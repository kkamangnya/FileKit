import { FolderTree, Search } from "lucide-react";
import { useState } from "react";

import { WorkspaceGrid } from "@/components/layout/WorkspaceGrid";
import { Badge } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/Card";
import { Label, Select } from "@/components/ui/Form";
import { DuplicateResults } from "@/features/files/DuplicateResults";
import { OutputDirectoryField } from "@/features/files/OutputDirectoryField";
import { useI18n } from "@/lib/i18n";
import { isTauriRuntime, organizeFiles, scanDuplicates } from "@/lib/tauri";
import { useFileKit } from "@/stores/fileKitStore";
import type { OrganizeOptions } from "@/types";

export function OrganizerPage() {
  const {
    selectedFiles, outputDirectory, createJob, updateJob, addLog, jobs, completeJob, failJob,
    organizerMode: mode, setOrganizerMode, duplicateScan, setDuplicateScan,
  } = useFileKit();
  const { t } = useI18n();
  const [preserveOriginal, setPreserveOriginal] = useState(true);
  const [overwrite, setOverwrite] = useState(false);
  const scanning = jobs.some((job) => job.id === duplicateScan?.jobId && job.status === "running");
  const duplicates = mode === "duplicates";
  const hasFiles = selectedFiles.length > 0;

  const runScan = async () => {
    if (!hasFiles || scanning || !isTauriRuntime()) return;
    const jobId = createJob(t("scan.start"));
    setDuplicateScan(jobId);
    try {
      const report = await scanDuplicates(selectedFiles.map((file) => file.path), jobId);
      const message = t("scan.summary", {
        scanned: report.scanned, hashed: report.hashed, groups: report.groups.length,
      });
      setDuplicateScan(jobId, report);
      if (report.skipped && !report.scanned) {
        failJob(jobId, t("scan.noFiles"));
      } else {
        updateJob(jobId, { status: "success", progress: 100, message });
        addLog("success", message);
      }
      if (report.skipped) addLog("warning", t("scan.skipped", { count: report.skipped }));
    } catch (error) {
      failJob(jobId, error);
    }
  };

  const run = async () => {
    if (!hasFiles) {
      addLog("warning", t("organizer.selectBefore"));
      return;
    }
    if (!outputDirectory?.trim()) {
      addLog("warning", t("organizer.chooseOutput"));
      return;
    }
    if (!preserveOriginal && !window.confirm(t("organizer.confirmMove"))) return;
    if (overwrite && !window.confirm(t("organizer.confirmOverwrite"))) return;

    const jobId = createJob(t("organizer.job"));
    try {
      const result = await organizeFiles(
        selectedFiles.map((file) => file.path),
        { mode, outputDir: outputDirectory, preserveOriginal, overwrite },
        jobId,
      );
      completeJob(jobId, result);
    } catch (error) {
      failJob(jobId, error);
    }
  };

  return (
    <WorkspaceGrid
      beforeFiles={duplicates && duplicateScan?.report && (
        <DuplicateResults key={duplicateScan.jobId} report={duplicateScan.report} />
      )}
      options={
        <Card>
          <CardHeader className="flex items-center justify-between gap-3">
            <CardTitle>{t("organizer.options")}</CardTitle>
            <Badge tone="green">{t(duplicates ? "scan.readOnly" : "common.mvpReady")}</Badge>
          </CardHeader>
          <CardContent className="space-y-4">
            <div className="space-y-2">
              <Label htmlFor="organizer-mode">{t("organizer.mode")}</Label>
              <Select
                id="organizer-mode"
                value={mode}
                onChange={(event) => setOrganizerMode(event.target.value as OrganizeOptions["mode"])}
              >
                <option value="extension">{t("organizer.byExtension")}</option>
                <option value="duplicates">{t("organizer.duplicates")}</option>
                <option disabled value="date">{t("organizer.byDate")} · {t("compress.future")}</option>
                <option disabled value="size">{t("organizer.bySize")} · {t("compress.future")}</option>
              </Select>
            </div>
            {duplicates ? (
              <>
                <p className="text-sm leading-relaxed text-muted-foreground">{t("scan.hint")}</p>
                {!isTauriRuntime() ? (
                  <p className="text-sm text-muted-foreground">{t("scan.desktopOnly")}</p>
                ) : !hasFiles ? (
                  <p className="text-sm text-muted-foreground">{t("scan.select")}</p>
                ) : duplicateScan?.stale && (
                  <p role="status" className="text-sm text-muted-foreground">{t("scan.stale")}</p>
                )}
                <Button className="w-full" variant="primary" onClick={runScan}
                  disabled={!hasFiles || scanning || !isTauriRuntime()}>
                  <Search className="h-4 w-4" aria-hidden />
                  {t(scanning ? "scan.running" : "scan.start")}
                </Button>
              </>
            ) : (
              <>
                <OutputDirectoryField />
                <div className="grid grid-cols-2 gap-3">
                  <label className="flex items-center gap-2 rounded-md border border-border bg-secondary px-3 py-2 text-sm">
                    <input type="checkbox" checked={preserveOriginal}
                      onChange={(event) => setPreserveOriginal(event.target.checked)} />
                    {t("organizer.copyFiles")}
                  </label>
                  <label className="flex items-center gap-2 rounded-md border border-border bg-secondary px-3 py-2 text-sm">
                    <input type="checkbox" checked={overwrite}
                      onChange={(event) => setOverwrite(event.target.checked)} />
                    {t("common.overwrite")}
                  </label>
                </div>
                {selectedFiles.some((file) => file.isDirectory) && (
                  <p className="text-sm text-muted-foreground">{t("organizer.filesOnly")}</p>
                )}
                <Button className="w-full" variant="primary" onClick={run}
                  disabled={!selectedFiles.some((file) => !file.isDirectory)}>
                  <FolderTree className="h-4 w-4" aria-hidden />
                  {t("organizer.organize")}
                </Button>
              </>
            )}
          </CardContent>
        </Card>
      }
    />
  );
}
