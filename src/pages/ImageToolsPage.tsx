import { useState } from "react";

import { WorkspaceGrid } from "@/components/layout/WorkspaceGrid";
import { useFileConfirmation } from "@/components/ui/FileConfirmation";
import { ImageOptionsPanel } from "@/features/images/ImageOptionsPanel";
import { useI18n } from "@/lib/i18n";
import { convertImages, isTauriRuntime } from "@/lib/tauri";
import { useFileKit } from "@/stores/fileKitStore";
import type { ImageConvertOptions } from "@/types";

const defaultOptions: ImageConvertOptions = {
  targetFormat: "webp",
  quality: 85,
  stripExif: true,
  overwrite: false,
  resize: {
    preserveAspectRatio: true,
  },
};

export function ImageToolsPage() {
  const { selectedFiles, outputDirectory, createJob, completeJob, failJob, addLog } = useFileKit();
  const { t } = useI18n();
  const confirmAction = useFileConfirmation();
  const [options, setOptions] = useState<ImageConvertOptions>(defaultOptions);

  const runConvert = async () => {
    if (selectedFiles.length === 0) {
      addLog("warning", t("image.selectBeforeConvert"));
      return;
    }

    if (!isTauriRuntime()) {
      addLog("warning", t("image.desktopOnlyConvert"));
      return;
    }

    if (options.overwrite && !(await confirmAction("image.confirmOverwrite"))) {
      return;
    }

    const jobId = createJob(t("image.jobConvert"));
    try {
      const result = await convertImages(
        selectedFiles.map((file) => file.path),
        { ...options, outputDir: outputDirectory },
        jobId,
      );
      completeJob(jobId, result);
    } catch (error) {
      failJob(jobId, error);
    }
  };

  return (
    <WorkspaceGrid
      options={
        <ImageOptionsPanel
          options={options}
          onChange={setOptions}
          onConvert={runConvert}
          disabled={selectedFiles.length === 0}
        />
      }
    />
  );
}
