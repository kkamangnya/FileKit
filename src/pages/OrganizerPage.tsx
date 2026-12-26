import { Folder, FolderTree, Search } from "lucide-react";
import { useMemo, useState } from "react";
import { desktopDir, downloadDir } from "@tauri-apps/api/path";

import { WorkspaceGrid } from "@/components/layout/WorkspaceGrid";
import { useFileConfirmation } from "@/components/ui/FileConfirmation";
import { Badge } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/Card";
import { Input, Label, Select } from "@/components/ui/Form";
import { DuplicateResults } from "@/features/files/DuplicateResults";
import { OutputDirectoryField } from "@/features/files/OutputDirectoryField";
import { useI18n } from "@/lib/i18n";
import { isTauriRuntime, organizeFiles, scanDuplicates } from "@/lib/tauri";
import { useFileKit } from "@/stores/fileKitStore";
import { toErrorMessage } from "@/lib/utils";
import type { OrganizeOptions } from "@/types";

export function OrganizerPage() {
  const {
    selectedFiles, addFiles, outputDirectory, createJob, updateJob, addLog, jobs, completeJob, failJob,
    organizerMode: mode, setOrganizerMode, duplicateScan, setDuplicateScan,
  } = useFileKit();
  const { t } = useI18n();
  const confirmAction = useFileConfirmation();
  const [preserveOriginal, setPreserveOriginal] = useState(true);
  const [overwrite, setOverwrite] = useState(false);
  const [recursive, setRecursive] = useState(false);
  const [unit, setUnit] = useState<OrganizeOptions["dateUnit"]>("day");
  const [limits, setLimits] = useState(["1", "10", "100"]);
  const [busy, setBusy] = useState(false);
  const [preview, setPreview] = useState<{ options: OrganizeOptions; files: typeof selectedFiles; rows: string[]; count: string }>();
  const [a, b, c] = limits.map(Number);
  const valid = mode !== "size" || ([a, b, c].every(Number.isSafeInteger) && 0 < a && a < b && b < c && c <= 17592186044415);
  const options = useMemo<OrganizeOptions>(() => ({
    mode, outputDir: outputDirectory?.trim() ?? "", preserveOriginal, overwrite, dateUnit: unit,
    sizeLimitsMib: mode === "size" ? limits.map(Number) : undefined, recursive,
  }), [mode, outputDirectory, preserveOriginal, overwrite, unit, limits, recursive]);

  const addPreset = async (getFolder: () => Promise<string>) => {
    try { addFiles([await getFolder()]); }
    catch (error) { addLog("error", toErrorMessage(error)); }
  };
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

  const run = async (dryRun: boolean) => {
    if (!hasFiles) {
      addLog("warning", t("organizer.selectBefore"));
      return;
    }
    if (!outputDirectory?.trim()) {
      addLog("warning", t("organizer.chooseOutput"));
      return;
    }
    if (!valid || busy) return;
    if (!dryRun && !preserveOriginal && !(await confirmAction("organizer.confirmMove", "organizer.move"))) return;
    if (!dryRun && overwrite && !(await confirmAction("organizer.confirmOverwrite"))) return;
    const jobId = dryRun ? undefined : createJob(t("organizer.job"));
    setBusy(true);
    setPreview(undefined);
    try {
      const result = await organizeFiles(selectedFiles.map((file) => file.path), options, jobId, dryRun);
      if (jobId) completeJob(jobId, result);
      else setPreview({ options, files: selectedFiles, rows: result.logs, count: result.message });
    } catch (error) {
      if (jobId) failJob(jobId, error);
      else addLog("error", toErrorMessage(error));
    } finally {
      setBusy(false);
    }
  };

  return (
    <WorkspaceGrid
      beforeFiles={duplicates ? (
        duplicateScan?.report && <DuplicateResults key={duplicateScan.jobId} report={duplicateScan.report} />
      ) : preview && preview.options === options && preview.files === selectedFiles && (
        <Card>
          <CardHeader className="flex items-center justify-between gap-2">
            <CardTitle>{t("organizer.previewTitle", { count: preview.count })}</CardTitle>
            <Badge tone={preserveOriginal ? "blue" : "amber"}>
              {t(preserveOriginal ? "organizer.copyFiles" : "organizer.move")}
            </Badge>
          </CardHeader>
          <CardContent className="space-y-3">
            <div className="break-all text-xs text-muted-foreground">{options.outputDir}</div>
            <ul className="max-h-60 space-y-1 overflow-y-auto" aria-live="polite">
              {preview.rows.map((row) => (
                <li key={row} className="flex items-center gap-2 rounded-md bg-secondary px-3 py-2 text-sm">
                  <Folder className="h-4 w-4 shrink-0 text-primary" aria-hidden />
                  <span className="break-all">{row}</span>
                </li>
              ))}
            </ul>
          </CardContent>
        </Card>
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
                <option value="date">{t("organizer.byDate")}</option>
                <option value="size">{t("organizer.bySize")}</option>
                <option value="duplicates">{t("organizer.duplicates")}</option>
              </Select>
            </div>
            {isTauriRuntime() && (
              <div className="flex flex-wrap gap-2">
                <Button size="sm" onClick={() => addPreset(downloadDir)}>+ {t("organizer.downloads")}</Button>
                <Button size="sm" onClick={() => addPreset(desktopDir)}>+ {t("organizer.desktop")}</Button>
              </div>
            )}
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
                {mode === "date" && (
                  <div className="space-y-2">
                    <Label htmlFor="date-unit">{t("organizer.dateUnit")}</Label>
                    <Select id="date-unit" value={unit} onChange={(event) => setUnit(event.target.value as OrganizeOptions["dateUnit"])}>
                      <option value="day">{t("organizer.day")}</option>
                      <option value="month">{t("organizer.month")}</option>
                      <option value="year">{t("organizer.year")}</option>
                    </Select>
                  </div>
                )}
                {mode === "size" && (
                  <fieldset className="space-y-2">
                    <legend className="text-sm font-medium">{t("organizer.limits")}</legend>
                    <div className="grid grid-cols-3 gap-2">
                      {limits.map((value, index) => (
                        <Input key={index} type="number" min={1} aria-label={t("organizer.limits") + " " + (index + 1)}
                          value={value} onChange={(event) => setLimits(limits.map((v, i) => i === index ? event.target.value : v))} />
                      ))}
                    </div>
                    <p className={valid ? "text-xs text-muted-foreground" : "text-xs text-destructive"}>
                      {valid ? t("organizer.bands", { a, b, c }) : t("organizer.limitError")}
                    </p>
                  </fieldset>
                )}
                <OutputDirectoryField />
                <p className="text-xs leading-relaxed text-muted-foreground">{t("organizer.modeHelp")}</p>
                <label className="flex items-center gap-2 text-sm">
                  <input type="checkbox" checked={recursive} onChange={(e) => setRecursive(e.target.checked)} />
                  {t("organizer.recursive")}
                </label>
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
                <div className="grid grid-cols-2 gap-2">
                  <Button onClick={() => run(true)} disabled={!hasFiles || !valid || busy}>
                    {t("organizer.preview")}
                  </Button>
                  <Button variant={preserveOriginal ? "primary" : "danger"} onClick={() => run(false)}
                    disabled={!hasFiles || !valid || busy}>
                    <FolderTree className="h-4 w-4" aria-hidden />
                    {busy ? t("common.busy") : t(preserveOriginal ? "organizer.organize" : "organizer.move")}
                  </Button>
                </div>
              </>
            )}
          </CardContent>
        </Card>
      }
    />
  );
}
