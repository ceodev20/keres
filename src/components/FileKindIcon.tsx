import {
  File,
  FileArchive,
  FileAudio,
  FileCode,
  FileImage,
  FileSpreadsheet,
  FileText,
  FileVideo,
  Folder,
  type LucideIcon,
} from "lucide-react";

import { fileKind } from "../services/files";

const ICONS: Record<string, LucideIcon> = {
  sheet: FileSpreadsheet,
  doc: FileText,
  image: FileImage,
  audio: FileAudio,
  video: FileVideo,
  archive: FileArchive,
  code: FileCode,
  file: File,
};

/** Folder or extension-aware file icon for saved-files listings. */
export function FileKindIcon({
  name,
  isDir,
  size = 14,
  className,
}: {
  name: string;
  isDir: boolean;
  size?: number;
  className?: string;
}) {
  if (isDir) return <Folder size={size} className={className ?? "shrink-0 text-brand-500"} />;
  const Icon = ICONS[fileKind(name)] ?? File;
  return <Icon size={size} className={className ?? "shrink-0 text-faint"} aria-hidden="true" />;
}
