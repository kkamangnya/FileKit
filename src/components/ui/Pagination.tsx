import { ChevronLeft, ChevronRight } from "lucide-react";

import { Button } from "@/components/ui/Button";
import { useI18n } from "@/lib/i18n";

interface PaginationProps {
  page: number;
  pages: number;
  onChange: (page: number) => void;
}

export function Pagination({ page, pages, onChange }: PaginationProps) {
  const { t } = useI18n();
  if (pages < 2) return null;

  return (
    <div className="flex items-center justify-end gap-2 text-xs text-muted-foreground">
      <Button variant="ghost" size="icon" className="h-7 w-7" disabled={page === 0}
        aria-label={t("files.previous")} onClick={() => onChange(page - 1)}>
        <ChevronLeft className="h-4 w-4" aria-hidden />
      </Button>
      <span className="tabular-nums" aria-live="polite">{page + 1} / {pages}</span>
      <Button variant="ghost" size="icon" className="h-7 w-7" disabled={page + 1 >= pages}
        aria-label={t("files.next")} onClick={() => onChange(page + 1)}>
        <ChevronRight className="h-4 w-4" aria-hidden />
      </Button>
    </div>
  );
}
