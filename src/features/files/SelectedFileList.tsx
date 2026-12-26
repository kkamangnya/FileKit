import { File, Folder, Search, X } from "lucide-react";
import { memo, useEffect, useMemo, useRef, useState } from "react";

import { Badge } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/Card";
import { Pagination } from "@/components/ui/Pagination";
import { useI18n } from "@/lib/i18n";
import { formatBytes } from "@/lib/utils";
import { useFileKit } from "@/stores/fileKitStore";
import type { FileEntry } from "@/types";

const PAGE_SIZE = 30;

export function SelectedFileList() {
  const { selectedFiles, removeFile } = useFileKit();
  return <FileList files={selectedFiles} removeFile={removeFile} />;
}

interface FileListProps {
  files: FileEntry[];
  removeFile: (id: string) => void;
}

// Keep job progress and log updates out of the file list's render path.
const FileList = memo(function FileList({ files, removeFile }: FileListProps) {
  const { t } = useI18n();
  const total = useMemo(() => {
    let bytes = 0;
    let known = 0;
    for (const file of files) {
      if (file.size !== undefined) {
        bytes += file.size;
        known++;
      }
    }
    if (!known) return "";
    return known === files.length ? formatBytes(bytes) : t("files.knownSize", { size: formatBytes(bytes) });
  }, [files, t]);

  return (
    <Card className="min-w-0">
      <CardHeader className="flex flex-wrap items-center justify-between gap-2">
        <CardTitle>{t("files.title")}</CardTitle>
        <div className="flex items-center gap-2 text-xs text-muted-foreground">
          {total && <span>{total}</span>}
          <Badge tone="blue">{t("common.itemCount", { count: files.length })}</Badge>
        </div>
      </CardHeader>
      <CardContent>
        {files.length === 0 ? (
          <div className="flex h-32 items-center justify-center rounded-md border border-dashed border-border text-sm text-muted-foreground">
            {t("common.noFiles")}
          </div>
        ) : (
          <SearchableFiles files={files} removeFile={removeFile} />
        )}
      </CardContent>
    </Card>
  );
});

function SearchableFiles({ files, removeFile }: FileListProps) {
  const { t } = useI18n();
  const search = useRef<HTMLInputElement>(null);
  const [query, setQuery] = useState("");
  const [page, setPage] = useState(0);
  const term = query.trim().toLowerCase();
  const matches = useMemo(
    () => term ? files.filter((file) => file.path.toLowerCase().includes(term)) : files,
    [files, term],
  );
  const pages = Math.ceil(matches.length / PAGE_SIZE);
  const current = Math.max(0, Math.min(page, pages - 1));
  const start = current * PAGE_SIZE;

  useEffect(() => {
    const focusSearch = (event: KeyboardEvent) => {
      if (event.ctrlKey && !event.altKey && !event.shiftKey && event.code === "KeyF") {
        event.preventDefault();
        search.current?.select();
      }
    };
    window.addEventListener("keydown", focusSearch);
    return () => window.removeEventListener("keydown", focusSearch);
  }, []);

  return (
    <div className="space-y-3">
      <div className="relative">
        <Search className="pointer-events-none absolute left-3 top-3 h-4 w-4 text-muted-foreground" aria-hidden />
        <input
          ref={search}
          type="search"
          aria-label={t("files.search")}
          aria-keyshortcuts="Control+f"
          className="h-10 w-full rounded-md border border-input bg-background pl-9 pr-3 text-sm outline-none placeholder:text-muted-foreground focus:border-primary focus:ring-2 focus:ring-ring"
          placeholder={t("files.search") + "  ·  Ctrl+F"}
          value={query}
          onChange={(event) => {
            setQuery(event.target.value);
            setPage(0);
          }}
        />
      </div>
      {term && (
        <p role="status" className="text-xs text-muted-foreground">
          {t("files.filterNotice", { count: matches.length, total: files.length })}
        </p>
      )}
      <div key={current} className="max-h-80 space-y-1 overflow-y-auto scrollbar-thin">
        {matches.slice(start, start + PAGE_SIZE).map((file) => {
          const Icon = file.isDirectory ? Folder : File;
          const label = t("files.remove", { name: file.name });
          return (
            <div key={file.id} className="flex items-center gap-3 rounded-md bg-secondary px-3 py-2">
              <Icon className="h-4 w-4 shrink-0 text-primary" aria-hidden />
              <div className="min-w-0 flex-1" title={file.path}>
                <div className="truncate text-sm font-medium">{file.name}</div>
                {file.path !== file.name && (
                  <div className="truncate text-xs text-muted-foreground">{file.path}</div>
                )}
              </div>
              {file.isDirectory ? <Badge>{t("files.folder")}</Badge> : file.size !== undefined && (
                <span className="shrink-0 text-xs tabular-nums text-muted-foreground">{formatBytes(file.size)}</span>
              )}
              <Button variant="ghost" size="icon" className="h-7 w-7" title={label} aria-label={label}
                onClick={() => removeFile(file.id)}>
                <X className="h-4 w-4" aria-hidden />
              </Button>
            </div>
          );
        })}
      </div>
      <Pagination page={current} pages={pages} onChange={setPage} />
    </div>
  );
}
