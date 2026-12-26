import { useState, type DragEvent } from "react";
import { FilePlus2, FolderPlus, UploadCloud, X } from "lucide-react";

import { Button } from "@/components/ui/Button";
import { useFilePicker } from "@/hooks/useFilePicker";
import { useTauriDragDrop } from "@/hooks/useTauriDragDrop";
import { useI18n } from "@/lib/i18n";
import { isTauriRuntime } from "@/lib/tauri";
import { cn } from "@/lib/utils";
import { useFileKit } from "@/stores/fileKitStore";

export function FileDropzone() {
  const { addFiles, addLog, clearFiles, selectedFiles } = useFileKit();
  const { t } = useI18n();
  const { selectFiles, selectFolder, canPickFolder } = useFilePicker();
  const [dragging, setDragging] = useState(false);
  const hasFiles = selectedFiles.length > 0;

  useTauriDragDrop(addFiles);

  const handleDrop = (event: DragEvent<HTMLDivElement>) => {
    event.preventDefault();
    setDragging(false);
    if (isTauriRuntime()) return;
    const files = Array.from(event.dataTransfer.files);
    addFiles(files.map((file) => ({ path: file.name, size: file.size })));
    if (files.length) addLog("warning", t("dropzone.browserWarning"));
  };

  return (
    <div
      onDragOver={(event) => {
        event.preventDefault();
        setDragging(true);
      }}
      onDragLeave={() => setDragging(false)}
      onDrop={handleDrop}
      className={cn(
        "flex flex-wrap items-center justify-between gap-4 rounded-lg border border-dashed border-primary/40 bg-card px-5 transition-colors",
        hasFiles ? "py-4" : "py-7",
        dragging && "border-primary bg-accent",
      )}
    >
      <div className="flex min-w-0 flex-1 items-center gap-4">
        <div className="flex h-11 w-11 shrink-0 items-center justify-center rounded-lg bg-primary/10 text-primary">
          <UploadCloud className="h-6 w-6" aria-hidden />
        </div>
        <div className="min-w-0">
          <h2 className="text-base font-semibold">{t("dropzone.title")}</h2>
          {!hasFiles && <p className="mt-1 text-sm text-muted-foreground">{t("dropzone.body")}</p>}
        </div>
      </div>
      <div className="flex flex-wrap items-center gap-2">
        <Button variant="primary" title="Ctrl+O" onClick={selectFiles}>
          <FilePlus2 className="h-4 w-4" aria-hidden />
          {t("common.chooseFiles")}
        </Button>
        {canPickFolder && (
          <Button title="Ctrl+Shift+O" aria-keyshortcuts="Control+Shift+o" onClick={selectFolder}>
            <FolderPlus className="h-4 w-4" aria-hidden />
            {t("files.addFolder")}
          </Button>
        )}
        {hasFiles && (
          <Button variant="ghost" onClick={clearFiles}>
            <X className="h-4 w-4" aria-hidden />
            {t("common.clear")}
          </Button>
        )}
      </div>
    </div>
  );
}
