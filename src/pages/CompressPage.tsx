import { useState } from "react";

import { WorkspaceGrid } from "@/components/layout/WorkspaceGrid";
import { useFileConfirmation } from "@/components/ui/FileConfirmation";
import { CompressionOptionsPanel } from "@/features/compression/CompressionOptionsPanel";
import { useI18n } from "@/lib/i18n";
import { compressFiles, extractArchive } from "@/lib/tauri";
import { useFileKit } from "@/stores/fileKitStore";
import type { CompressionOptions, ExtractOptions } from "@/types";

const defaultOptions: CompressionOptions = {
  format: "zip",
  preservePaths: true,
  overwrite: false,
};

export function CompressPage() {
  const { selectedFiles, outputDirectory, createJob, completeJob, failJob, addLog } = useFileKit();
  const { t } = useI18n();
  const confirmAction = useFileConfirmation();
  const [options, setOptions] = useState<CompressionOptions>(defaultOptions);
  const disabled = selectedFiles.length === 0;

  const runCompress = async () => {
    if (disabled) {
      addLog("warning", t("compress.selectBeforeCompress"));
      return;
    }

    if (options.overwrite && !(await confirmAction("compress.confirmOverwriteOutput"))) {
      return;
    }

    const jobId = createJob(t("compress.jobCompress"));
    try {
      const result = await compressFiles(
        selectedFiles.map((file) => file.path),
        { ...options, outputDir: outputDirectory },
        jobId,
      );
      completeJob(jobId, result);
    } catch (error) {
      failJob(jobId, error);
    }
  };

  const runExtract = async () => {
    if (selectedFiles.length !== 1) {
      addLog("warning", t("compress.selectBeforeExtract"));
      return;
    }

    if (options.overwrite && !(await confirmAction("compress.confirmOverwriteExtract"))) {
      return;
    }

    const jobId = createJob(t("compress.jobExtract"));
    const extractOptions: ExtractOptions = {
      outputDir: outputDirectory,
      password: options.password,
      overwrite: options.overwrite,
    };

    try {
      const result = await extractArchive(selectedFiles[0].path, extractOptions, jobId);
      completeJob(jobId, result);
    } catch (error) {
      failJob(jobId, error);
    }
  };

  return (
    <WorkspaceGrid
      options={
        <CompressionOptionsPanel
          options={options}
          onChange={setOptions}
          onCompress={runCompress}
          onExtract={runExtract}
          disabled={disabled}
        />
      }
    />
  );
}
