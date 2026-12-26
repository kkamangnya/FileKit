import { Check, Copy, CopyCheck, TriangleAlert } from "lucide-react";
import { memo, useState } from "react";

import { Button } from "@/components/ui/Button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/Card";
import { Pagination } from "@/components/ui/Pagination";
import { useI18n } from "@/lib/i18n";
import { formatBytes } from "@/lib/utils";
import type { DuplicateReport } from "@/types";

const GROUPS_PER_PAGE = 8;
const PATHS_PER_STEP = 5;

export const DuplicateResults = memo(function DuplicateResults({ report }: { report: DuplicateReport }) {
  const { t } = useI18n();
  const [page, setPage] = useState(0);
  const { scanned, hashed, groups, skipped } = report;
  const start = page * GROUPS_PER_PAGE;

  return (
    <Card>
      <CardHeader className="flex items-center justify-between gap-2">
        <CardTitle className="flex items-center gap-2">
          <CopyCheck className="h-4 w-4 text-primary" aria-hidden />
          {t("scan.results")}
        </CardTitle>
        <Pagination page={page} pages={Math.ceil(groups.length / GROUPS_PER_PAGE)} onChange={setPage} />
      </CardHeader>
      <CardContent className="space-y-3">
        <p role="status" className="text-sm text-muted-foreground">
          {t("scan.summary", { scanned, hashed, groups: groups.length })}
        </p>
        {skipped > 0 && (
          <p className="flex items-start gap-2 text-xs text-amber-700 dark:text-amber-300">
            <TriangleAlert className="h-4 w-4 shrink-0" aria-hidden />
            {t("scan.skipped", { count: skipped })}
          </p>
        )}
        {!groups.length && (
          <p className="text-sm">{t(scanned ? "scan.none" : "scan.noFiles")}</p>
        )}
        {groups.slice(start, start + GROUPS_PER_PAGE).map((group) => (
          <DuplicateGroup key={group.paths[0]} group={group} />
        ))}
      </CardContent>
    </Card>
  );
});

function DuplicateGroup({ group }: { group: DuplicateReport["groups"][number] }) {
  const { t } = useI18n();
  const [visible, setVisible] = useState(PATHS_PER_STEP);
  const [copyStatus, setCopyStatus] = useState<"idle" | "copied" | "failed">("idle");
  const { paths, size } = group;

  const copyPaths = async () => {
    try {
      await navigator.clipboard.writeText(paths.join("\r\n"));
      setCopyStatus("copied");
    } catch {
      setCopyStatus("failed");
    }
  };

  return (
    <div className="rounded-md border border-border">
      <div className="flex flex-wrap items-center justify-between gap-1 bg-secondary px-3 py-1.5">
        <span className="text-sm font-medium">{t("scan.copies", { count: paths.length, size: formatBytes(size) })}</span>
        <Button variant="ghost" size="sm" onClick={copyPaths}>
          {copyStatus === "copied" ? <Check className="h-4 w-4" aria-hidden /> : <Copy className="h-4 w-4" aria-hidden />}
          {t(copyStatus === "copied" ? "scan.copied" : "scan.copy")}
        </Button>
      </div>
      {copyStatus === "failed" && <p role="alert" className="px-3 pt-2 text-xs text-destructive">{t("scan.copyFailed")}</p>}
      <ul className="divide-y divide-border px-3 text-xs">
        {paths.slice(0, visible).map((path) => (
          <li key={path} className="select-text break-all py-2">{path}</li>
        ))}
      </ul>
      {visible < paths.length && (
        <Button variant="ghost" size="sm" onClick={() => setVisible(visible + PATHS_PER_STEP)}>
          {t("scan.showMore")} ({paths.length - visible})
        </Button>
      )}
    </div>
  );
}
