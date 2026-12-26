import { WorkspaceGrid } from "@/components/layout/WorkspaceGrid";
import { CsvViewer } from "@/features/developer/CsvViewer";
import { HashTool } from "@/features/developer/HashTool";
import { JsonTool } from "@/features/developer/JsonTool";
import { TextUtilityTool } from "@/features/developer/TextUtilityTool";
import { useFileKit } from "@/stores/fileKitStore";

export function DeveloperToolsPage() {
  const { selectedFiles } = useFileKit();
  const file = selectedFiles.find((item) => ["csv", "tsv"].includes(item.extension));
  return (
    <WorkspaceGrid
      options={<HashTool />}
      beforeFiles={file && <CsvViewer key={file.id} path={file.path} />}
      extra={
        <div className="grid min-w-0 gap-5 2xl:grid-cols-2">
          <JsonTool />
          <TextUtilityTool />
          {!file && <CsvViewer />}
        </div>
      }
    />
  );
}
