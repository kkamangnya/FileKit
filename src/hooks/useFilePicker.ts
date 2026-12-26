import { useCallback } from "react";

import { isTauriRuntime, pickDirectory, pickFiles } from "@/lib/tauri";
import { toErrorMessage } from "@/lib/utils";
import { useFileKit } from "@/stores/fileKitStore";

export function useFilePicker() {
  const { activePage, addFiles, addLog } = useFileKit();
  const canPickFolder = isTauriRuntime() && ["dashboard", "compress", "organizer"].includes(activePage);

  const selectFiles = useCallback(async () => {
    try {
      addFiles(await pickFiles());
    } catch (error) {
      addLog("warning", toErrorMessage(error));
    }
  }, [addFiles, addLog]);

  const selectFolder = useCallback(async () => {
    if (!canPickFolder) return;
    try {
      const directory = await pickDirectory();
      if (directory) addFiles([directory]);
    } catch (error) {
      addLog("warning", toErrorMessage(error));
    }
  }, [addFiles, addLog, canPickFolder]);

  return { selectFiles, selectFolder, canPickFolder };
}
