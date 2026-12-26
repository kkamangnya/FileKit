import { createContext, useCallback, useContext, useEffect, useRef, useState, type ReactNode } from "react";
import { TriangleAlert } from "lucide-react";

import { Button } from "@/components/ui/Button";
import { useI18n, type I18nKey } from "@/lib/i18n";
import { useFileKit } from "@/stores/fileKitStore";

type Prompt = { message: I18nKey; action: I18nKey };
type ConfirmFileAction = (message: I18nKey, action?: I18nKey) => Promise<boolean>;

const ConfirmationContext = createContext<ConfirmFileAction>(async () => false);

export function useFileConfirmation() {
  return useContext(ConfirmationContext);
}

// WebView hosts can replace window.confirm with an asynchronous function.
// Only the explicit action button can resolve a request with approval.
export function FileConfirmationProvider({ children }: { children: ReactNode }) {
  const { t } = useI18n();
  const { outputDirectory } = useFileKit();
  const dialog = useRef<HTMLDialogElement>(null);
  const pending = useRef<((approved: boolean) => void) | null>(null);
  const [prompt, setPrompt] = useState<Prompt | null>(null);

  const ask = useCallback<ConfirmFileAction>((message, action = "common.overwrite") => {
    if (pending.current) return Promise.resolve(false);
    return new Promise<boolean>((resolve) => {
      pending.current = resolve;
      setPrompt({ message, action });
    });
  }, []);

  const finish = useCallback((approved: boolean) => {
    const resolve = pending.current;
    pending.current = null;
    setPrompt(null);
    resolve?.(approved);
  }, []);

  useEffect(() => {
    if (!prompt) return;
    const element = dialog.current;
    if (!element) return finish(false);
    element.returnValue = "";
    try {
      element.showModal();
    } catch {
      finish(false);
    }
  }, [prompt, finish]);

  useEffect(() => () => pending.current?.(false), []);

  return (
    <ConfirmationContext.Provider value={ask}>
      {children}
      <dialog
        ref={dialog}
        aria-labelledby="file-confirmation-title"
        aria-describedby={outputDirectory ? "file-confirmation-output" : undefined}
        className="m-auto w-[min(90vw,28rem)] rounded-xl border bg-card p-6 text-card-foreground shadow-xl backdrop:bg-black/40"
        onKeyDown={(event) => {
          event.stopPropagation();
          if (event.ctrlKey && ["KeyO", "KeyF"].includes(event.code)) event.preventDefault();
        }}
        onClose={(event) => finish(event.currentTarget.returnValue === "approve")}
      >
        {prompt && (
          <>
            <div className="flex items-start gap-3">
              <TriangleAlert className="mt-0.5 h-5 w-5 shrink-0 text-destructive" aria-hidden />
              <h2 id="file-confirmation-title" className="text-base font-semibold">{t(prompt.message)}</h2>
            </div>
            {outputDirectory && (
              <div id="file-confirmation-output" className="mt-4 break-all rounded-md bg-secondary p-3 text-sm">
                <p className="mb-1 text-xs text-muted-foreground">{t("common.outputDirectory")}</p>
                {outputDirectory}
              </div>
            )}
            <div className="mt-6 flex justify-end gap-2">
              <Button onClick={() => dialog.current?.close("cancel")}>{t("common.cancel")}</Button>
              <Button variant="danger" onClick={() => dialog.current?.close("approve")}>{t(prompt.action)}</Button>
            </div>
          </>
        )}
      </dialog>
    </ConfirmationContext.Provider>
  );
}
