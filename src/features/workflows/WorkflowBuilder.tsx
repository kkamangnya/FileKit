import { ArrowDown, ArrowUp, Play, Plus, Save, Trash2 } from "lucide-react";
import { useState } from "react";

import { Button } from "@/components/ui/Button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/Card";
import { Select } from "@/components/ui/Form";
import { useI18n, type I18nKey } from "@/lib/i18n";
import { runWorkflow } from "@/lib/tauri";
import { createId, toErrorMessage } from "@/lib/utils";
import { useFileKit } from "@/stores/fileKitStore";
import type { WorkflowStep } from "@/types";

const stepLabels: Record<string, I18nKey> = {
  "image.convert": "image.convert",
  "compression.zip": "compress.jobCompress",
  "pdf.merge": "pdf.merge",
  "organizer.extension": "organizer.byExtension",
  "organizer.date": "organizer.byDate",
  "organizer.size": "organizer.bySize",
};
const presetKey = "filekit.workflow.v1";

export function WorkflowBuilder() {
  const { selectedFiles, outputDirectory, workflowSteps: steps, setWorkflowSteps: setSteps,
    createJob, addLog, completeJob, failJob } = useFileKit();
  const { t } = useI18n();
  const [kind, setKind] = useState("organizer.extension");
  const [running, setRunning] = useState(false);
  const [saved, setSaved] = useState(() => !!localStorage.getItem(presetKey));

  const patch = (index: number, changes: Partial<WorkflowStep>) => {
    setSteps(steps.map((item, i) => i === index ? { ...item, ...changes } : item));
  };
  const move = (from: number, to: number) => {
    const next = steps.slice();
    [next[from], next[to]] = [next[to], next[from]];
    setSteps(next);
  };
  const save = () => {
    try {
      localStorage.setItem(presetKey, JSON.stringify(steps));
      setSaved(true);
      addLog("success", t("workflow.saved"));
    } catch (error) { addLog("error", toErrorMessage(error)); }
  };
  const restore = () => {
    try {
      const preset = JSON.parse(localStorage.getItem(presetKey) ?? "[]");
      if (!Array.isArray(preset) || !preset.every((step) => step &&
        Object.prototype.hasOwnProperty.call(stepLabels, step.kind) && typeof step.enabled === "boolean" && step.config)) {
        throw new Error(t("workflow.invalid"));
      }
      setSteps(preset.map((step) => ({ ...step, id: createId("step") })));
    } catch (error) { addLog("error", toErrorMessage(error)); }
  };
  const run = async () => {
    if (!outputDirectory?.trim()) return addLog("warning", t("organizer.chooseOutput"));
    const jobId = createJob(t("workflow.job"));
    setRunning(true);
    try {
      const result = await runWorkflow({
        name: "FileKit", inputPaths: selectedFiles.map((file) => file.path),
        outputDir: outputDirectory.trim(), steps,
      }, jobId);
      completeJob(jobId, result);
    } catch (error) { failJob(jobId, error); }
    finally { setRunning(false); }
  };

  return (
    <Card>
      <CardHeader><CardTitle>{t("workflow.model")}</CardTitle></CardHeader>
      <CardContent className="space-y-3">
        <p className="text-xs leading-relaxed text-muted-foreground">{t("workflow.hint")}</p>
        {steps.map((step, i) => (
          <div key={step.id} className="space-y-2 rounded-md border border-border bg-secondary p-2">
            <div className="flex items-center gap-1">
              <label className="flex min-w-0 flex-1 items-center gap-2 text-sm">
                <input type="checkbox" checked={step.enabled} onChange={() => patch(i, { enabled: !step.enabled })} />
                <span>{i + 1}. {t(stepLabels[step.kind])}</span>
              </label>
              <Button variant="ghost" size="icon" title={t("workflow.up")} disabled={!i} onClick={() => move(i, i - 1)}>
                <ArrowUp className="h-4 w-4" />
              </Button>
              <Button variant="ghost" size="icon" title={t("workflow.down")} disabled={i === steps.length - 1} onClick={() => move(i, i + 1)}>
                <ArrowDown className="h-4 w-4" />
              </Button>
              <Button variant="ghost" size="icon" title={t("workflow.removeStep")} onClick={() => setSteps(steps.filter((s) => s.id !== step.id))}>
                <Trash2 className="h-4 w-4" />
              </Button>
            </div>
            {step.kind === "image.convert" && (
              <Select aria-label={t("image.targetFormat")} value={String(step.config.targetFormat ?? "webp")}
                onChange={(e) => patch(i, { config: { ...step.config, targetFormat: e.target.value } })}>
                {["webp", "jpg", "png"].map((ext) => <option key={ext} value={ext}>{ext.toUpperCase()}</option>)}
              </Select>
            )}
          </div>
        ))}
        <div className="flex gap-2">
          <Select className="min-w-0" value={kind} aria-label={t("workflow.addStep")} onChange={(e) => setKind(e.target.value)}>
            {Object.entries(stepLabels).map(([key, label]) => <option key={key} value={key}>{t(label)}</option>)}
          </Select>
          <Button onClick={() => setSteps([...steps, {
            id: createId("step"), kind, label: t(stepLabels[kind]), enabled: true, config: {},
          }])}>
            <Plus className="h-4 w-4" />{t("workflow.addStep")}
          </Button>
        </div>
        <div className="flex flex-wrap gap-2">
          <Button size="sm" disabled={!steps.length} onClick={save}><Save className="h-4 w-4" />{t("workflow.save")}</Button>
          <Button size="sm" disabled={!saved} onClick={restore}>{t("workflow.restore")}</Button>
        </div>
        <Button className="w-full" variant="primary" disabled={running || !steps.some((s) => s.enabled) || !selectedFiles.length} onClick={run}>
          <Play className="h-4 w-4" />{t(running ? "common.busy" : "workflow.job")}
        </Button>
      </CardContent>
    </Card>
  );
}
