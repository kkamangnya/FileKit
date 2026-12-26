import {
  createContext,
  type PropsWithChildren,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useReducer,
} from "react";

import type {
  DuplicateReport,
  FileEntry,
  FileInput,
  JobEntry,
  JobStatus,
  LogEntry,
  LogLevel,
  OperationSummary,
  OrganizeOptions,
  PageId,
  PathInfo,
  ProgressPayload,
  ThemeMode,
  LanguageMode,
  WorkflowStep,
} from "@/types";
import { LanguageContext, translate } from "@/lib/i18n";
import { inspectPaths, isTauriRuntime } from "@/lib/tauri";
import { createFileEntry, createId, selectionKey, toErrorMessage } from "@/lib/utils";

type OrganizerMode = OrganizeOptions["mode"];
interface DuplicateScan {
  jobId: string;
  report?: DuplicateReport;
  stale?: boolean;
}

const LOG_LIMIT = 160;

interface FileKitState {
  activePage: PageId;
  selectedFiles: FileEntry[];
  organizerMode: OrganizerMode;
  duplicateScan?: DuplicateScan;
  outputDirectory?: string;
  jobs: JobEntry[];
  logs: LogEntry[];
  theme: ThemeMode;
  language: LanguageMode;
  workflowSteps: WorkflowStep[];
}

type Action =
  | { type: "set-page"; page: PageId }
  | { type: "add-files"; files: FileEntry[] }
  | { type: "file-info"; info: Map<string, PathInfo> }
  | { type: "organizer-mode"; mode: OrganizerMode }
  | { type: "duplicate-scan"; jobId: string; report?: DuplicateReport }
  | { type: "remove-file"; id: string }
  | { type: "clear-files" }
  | { type: "set-output-directory"; path?: string }
  | { type: "add-log"; level: LogLevel; message: string | string[] }
  | { type: "clear-logs" }
  | { type: "create-job"; job: JobEntry }
  | { type: "update-job"; id: string; patch: Partial<JobEntry> }
  | { type: "progress"; payload: ProgressPayload }
  | { type: "set-theme"; theme: ThemeMode }
  | { type: "set-language"; language: LanguageMode }
  | { type: "set-workflow-steps"; steps: WorkflowStep[] };

interface FileKitStore extends FileKitState {
  setActivePage: (page: PageId) => void;
  addFiles: (inputs: FileInput[]) => void;
  setOrganizerMode: (mode: OrganizerMode) => void;
  setDuplicateScan: (jobId: string, report?: DuplicateReport) => void;
  removeFile: (id: string) => void;
  clearFiles: () => void;
  setOutputDirectory: (path?: string) => void;
  addLog: (level: LogLevel, message: string | string[]) => void;
  completeJob: (id: string, result: OperationSummary) => void;
  failJob: (id: string, error: unknown) => void;
  clearLogs: () => void;
  createJob: (title: string) => string;
  updateJob: (id: string, patch: Partial<JobEntry>) => void;
  applyProgress: (payload: ProgressPayload) => void;
  setTheme: (theme: ThemeMode) => void;
  setLanguage: (language: LanguageMode) => void;
  setWorkflowSteps: (steps: WorkflowStep[]) => void;
}

const defaultWorkflowSteps: WorkflowStep[] = [
  {
    id: "step-image-webp",
    kind: "image.convert",
    label: "PNG/JPG to WEBP",
    enabled: true,
    config: { targetFormat: "webp", quality: 82 },
  },
  {
    id: "step-zip",
    kind: "compression.zip",
    label: "Compress output folder",
    enabled: true,
    config: { format: "zip", preservePaths: true },
  },
];

const initialState: FileKitState = {
  activePage: "dashboard",
  selectedFiles: [],
  organizerMode: "extension",
  jobs: [],
  logs: [],
  theme: getInitialTheme(),
  language: getInitialLanguage(),
  workflowSteps: defaultWorkflowSteps,
};

const FileKitContext = createContext<FileKitStore | null>(null);

function appendLogs(logs: LogEntry[], level: LogLevel, message: string | string[]): LogEntry[] {
  const messages = Array.isArray(message) ? message.slice(-LOG_LIMIT).reverse() : [message];
  if (messages.length === 0) return logs;
  const createdAt = new Date().toISOString();
  return [
    ...messages.map((message) => ({ id: createId("log"), level, message, createdAt })),
    ...logs.slice(0, LOG_LIMIT - messages.length),
  ];
}

function withSelection(state: FileKitState, selectedFiles: FileEntry[]): FileKitState {
  return {
    ...state,
    selectedFiles,
    duplicateScan: state.duplicateScan && { ...state.duplicateScan, stale: true, report: undefined },
  };
}

function reducer(state: FileKitState, action: Action): FileKitState {
  switch (action.type) {
    case "set-page":
      return { ...state, activePage: action.page };
    case "add-files": {
      const existing = new Set(state.selectedFiles.map((file) => selectionKey(file.path)));
      const next = action.files.filter((file) => {
        const key = selectionKey(file.path);
        if (existing.has(key)) return false;
        existing.add(key);
        return true;
      });
      const skipped = action.files.length - next.length;
      const message = translate(state.language, skipped ? "log.addedUnique" : "log.addedFiles", {
        count: next.length, skipped,
      });
      const updated = next.length ? withSelection(state, [...state.selectedFiles, ...next]) : state;
      return { ...updated, logs: appendLogs(state.logs, "info", message) };
    }
    case "file-info":
      return {
        ...state,
        selectedFiles: state.selectedFiles.map((file) => {
          const info = action.info.get(file.id);
          return info ? { ...file, isDirectory: info.isDirectory, size: info.size ?? undefined } : file;
        }),
      };
    case "remove-file":
      return withSelection(state, state.selectedFiles.filter((file) => file.id !== action.id));
    case "clear-files":
      return withSelection(state, []);
    case "organizer-mode":
      return { ...state, organizerMode: action.mode };
    case "duplicate-scan":
      if (action.report && (state.duplicateScan?.jobId !== action.jobId || state.duplicateScan.stale)) {
        return state;
      }
      return { ...state, duplicateScan: { jobId: action.jobId, report: action.report } };
    case "set-output-directory":
      return { ...state, outputDirectory: action.path };
    case "add-log":
      return { ...state, logs: appendLogs(state.logs, action.level, action.message) };
    case "clear-logs":
      return { ...state, logs: [] };
    case "create-job":
      return {
        ...state,
        jobs: [action.job, ...state.jobs].slice(0, 40),
      };
    case "update-job":
      return {
        ...state,
        jobs: state.jobs.map((job) => (job.id === action.id ? { ...job, ...action.patch } : job)),
      };
    case "progress":
      return {
        ...state,
        jobs: state.jobs.map((job) =>
          job.id === action.payload.jobId && !isTerminalStatus(job.status)
            ? {
                ...job,
                progress: action.payload.progress,
                status: action.payload.status,
                message: action.payload.message,
              }
            : job,
        ),
      };
    case "set-theme":
      return { ...state, theme: action.theme };
    case "set-language":
      return { ...state, language: action.language };
    case "set-workflow-steps":
      return { ...state, workflowSteps: action.steps };
    default:
      return state;
  }
}

export function FileKitProvider({ children }: PropsWithChildren) {
  const [state, dispatch] = useReducer(reducer, initialState);

  useEffect(() => {
    const root = document.documentElement;
    const systemDark = window.matchMedia("(prefers-color-scheme: dark)").matches;
    const shouldUseDark = state.theme === "dark" || (state.theme === "system" && systemDark);
    root.classList.toggle("dark", shouldUseDark);
    window.localStorage.setItem("filekit.theme", state.theme);
  }, [state.theme]);

  useEffect(() => {
    document.documentElement.lang = state.language === "ko" ? "ko" : "en";
    window.localStorage.setItem("filekit.language", state.language);
  }, [state.language]);

  const setActivePage = useCallback((page: PageId) => dispatch({ type: "set-page", page }), []);
  const setOrganizerMode = useCallback(
    (mode: OrganizerMode) => dispatch({ type: "organizer-mode", mode }), [],
  );
  const setDuplicateScan = useCallback(
    (jobId: string, report?: DuplicateReport) => dispatch({ type: "duplicate-scan", jobId, report }), [],
  );
  const addFiles = useCallback((inputs: FileInput[]) => {
    const files = inputs
      .map((input) => typeof input === "string"
        ? createFileEntry(input)
        : createFileEntry(input.path, input.size))
      .filter((file) => file.path.trim());
    if (!files.length) return;

    dispatch({ type: "add-files", files });
    if (!isTauriRuntime()) return;
    // Resolve metadata in one background request. IDs prevent a late response
    // from restoring files removed while the request was in flight.
    inspectPaths(files.map((file) => file.path)).then((results) => {
      const info = new Map<string, PathInfo>();
      results.forEach((entry, i) => {
        if (entry) info.set(files[i].id, entry);
      });
      if (info.size) dispatch({ type: "file-info", info });
    }).catch((error) => dispatch({ type: "add-log", level: "warning", message: toErrorMessage(error) }));
  }, []);
  const removeFile = useCallback((id: string) => dispatch({ type: "remove-file", id }), []);
  const clearFiles = useCallback(() => dispatch({ type: "clear-files" }), []);
  const setOutputDirectory = useCallback(
    (path?: string) => dispatch({ type: "set-output-directory", path }),
    [],
  );
  const addLog = useCallback(
    (level: LogLevel, message: string | string[]) => dispatch({ type: "add-log", level, message }),
    [],
  );
  const clearLogs = useCallback(() => dispatch({ type: "clear-logs" }), []);
  const createJob = useCallback((title: string) => {
    const id = createId("job");
    dispatch({
      type: "create-job",
      job: {
        id,
        title,
        status: "running",
        progress: 0,
        message: "Starting",
        createdAt: new Date().toISOString(),
        outputPaths: [],
      },
    });
    return id;
  }, []);
  const updateJob = useCallback(
    (id: string, patch: Partial<JobEntry>) => dispatch({ type: "update-job", id, patch }),
    [],
  );
  const completeJob = useCallback((id: string, result: OperationSummary) => {
    const success = result.status === "success";
    updateJob(id, {
      status: result.status,
      progress: success ? 100 : 0,
      message: result.message,
      outputPaths: result.outputPaths,
    });
    addLog(success ? "info" : "warning", result.logs);
    addLog(success ? "success" : "warning", result.message);
  }, [updateJob, addLog]);
  const failJob = useCallback((id: string, error: unknown) => {
    const reason = toErrorMessage(error);
    const cancelled = reason === "Job cancelled by user";
    const message = cancelled ? translate(state.language, "status.cancelled") : reason;
    updateJob(id, { status: cancelled ? "cancelled" : "failed", message });
    addLog(cancelled ? "warning" : "error", message);
  }, [updateJob, addLog, state.language]);
  const applyProgress = useCallback(
    (payload: ProgressPayload) => dispatch({ type: "progress", payload }),
    [],
  );
  const setTheme = useCallback((theme: ThemeMode) => dispatch({ type: "set-theme", theme }), []);
  const setLanguage = useCallback(
    (language: LanguageMode) => dispatch({ type: "set-language", language }),
    [],
  );
  const setWorkflowSteps = useCallback(
    (steps: WorkflowStep[]) => dispatch({ type: "set-workflow-steps", steps }),
    [],
  );

  const value = useMemo<FileKitStore>(
    () => ({
      ...state,
      setActivePage,
      addFiles,
      setOrganizerMode,
      setDuplicateScan,
      completeJob,
      failJob,
      removeFile,
      clearFiles,
      setOutputDirectory,
      addLog,
      clearLogs,
      createJob,
      updateJob,
      applyProgress,
      setTheme,
      setLanguage,
      setWorkflowSteps,
    }),
    [
      state,
      setActivePage,
      addFiles,
      setOrganizerMode,
      setDuplicateScan,
      completeJob,
      failJob,
      removeFile,
      clearFiles,
      setOutputDirectory,
      addLog,
      clearLogs,
      createJob,
      updateJob,
      applyProgress,
      setTheme,
      setLanguage,
      setWorkflowSteps,
    ],
  );

  return (
    <LanguageContext.Provider value={state.language}>
      <FileKitContext.Provider value={value}>{children}</FileKitContext.Provider>
    </LanguageContext.Provider>
  );
}

export function useFileKit() {
  const context = useContext(FileKitContext);
  if (!context) {
    throw new Error("useFileKit must be used inside FileKitProvider");
  }
  return context;
}

export function isTerminalStatus(status: JobStatus) {
  return status === "success" || status === "failed" || status === "cancelled" || status === "pending";
}

function getInitialTheme(): ThemeMode {
  if (typeof window === "undefined") return "system";
  const saved = window.localStorage.getItem("filekit.theme");
  return saved === "light" || saved === "dark" || saved === "system" ? saved : "system";
}

function getInitialLanguage(): LanguageMode {
  if (typeof window === "undefined") return "en";
  const saved = window.localStorage.getItem("filekit.language");
  if (saved === "en" || saved === "ko") return saved;
  return window.navigator.language.toLowerCase().startsWith("ko") ? "ko" : "en";
}
