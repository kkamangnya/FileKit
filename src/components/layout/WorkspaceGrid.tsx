import type { ReactNode } from "react";

import { FileDropzone } from "@/features/files/FileDropzone";
import { JobPanel } from "@/features/jobs/JobPanel";
import { SelectedFileList } from "@/features/files/SelectedFileList";

interface WorkspaceGridProps {
  options: ReactNode;
  extra?: ReactNode;
  beforeFiles?: ReactNode;
}

export function WorkspaceGrid({ options, extra, beforeFiles }: WorkspaceGridProps) {
  return (
    <div className="min-w-0 space-y-5">
      <FileDropzone />
      <div className="grid gap-5 lg:grid-cols-[minmax(0,1fr)_380px] xl:grid-cols-[minmax(0,1fr)_420px]">
        <div className="min-w-0 space-y-5">
          {beforeFiles}
          <SelectedFileList />
          {extra}
        </div>
        <div className="min-w-0 space-y-5">
          {options}
          <JobPanel />
        </div>
      </div>
    </div>
  );
}
