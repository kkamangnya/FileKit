import { AppShell } from "@/components/layout/AppShell";
import { FileConfirmationProvider } from "@/components/ui/FileConfirmation";

export default function App() {
  return (
    <FileConfirmationProvider>
      <AppShell />
    </FileConfirmationProvider>
  );
}
