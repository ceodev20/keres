// Cloud Files: account-scoped user files in R2 (not profile bundles).
//
// The object key is namespaced by account id and a fixed `files/` prefix, so a
// worker route can never address another account's objects or the encrypted
// profile-bundle namespace. Paths are user-facing relative paths; traversal,
// control characters, and absolute paths are rejected before any R2 call.

import { CloudError } from "./service.js";

export const MAX_CLOUD_FILE_BYTES = 50 * 1024 * 1024;
export const DEFAULT_CLOUD_FILES_QUOTA_BYTES = 10 * 1024 * 1024 * 1024;
const MAX_PATH_LENGTH = 512;
const MAX_SEGMENT_LENGTH = 180;

export interface CloudFileEntry {
  name: string;
  path: string;
  isDir: boolean;
  size: number;
  updatedMs: number;
  contentType: string | null;
}

export interface CloudFilesList {
  path: string;
  entries: CloudFileEntry[];
  usageBytes: number;
  quotaBytes: number;
}

export function cloudFilesQuota(configured: string | undefined): number {
  const value = Number(configured);
  return Number.isFinite(value) && value > 0 ? Math.floor(value) : DEFAULT_CLOUD_FILES_QUOTA_BYTES;
}

/**
 * Normalizes a user-facing cloud path and rejects anything that could escape
 * the account namespace. Empty string is the root.
 */
export function normalizeCloudPath(raw: string): string {
  let path = raw.trim().replace(/\\/g, "/").replace(/\/+/g, "/");
  if (!path) return "";
  while (path.startsWith("/")) path = path.slice(1);
  while (path.endsWith("/")) path = path.slice(0, -1);
  if (!path) return "";
  if (path.length > MAX_PATH_LENGTH) {
    throw new CloudError("CLOUD_FILES_INVALID_PATH", "That cloud file path is too long.", 400);
  }
  if (/[\u0000-\u001f\u007f]/.test(path)) {
    throw new CloudError("CLOUD_FILES_INVALID_PATH", "That cloud file path is invalid.", 400);
  }
  const segments = path.split("/");
  for (const segment of segments) {
    if (!segment || segment === "." || segment === ".." || segment.length > MAX_SEGMENT_LENGTH) {
      throw new CloudError("CLOUD_FILES_INVALID_PATH", "That cloud file path is invalid.", 400);
    }
  }
  return segments.join("/");
}

function workspacePrefix(accountId: string, workspaceId: string): string {
  const base = `files/${accountId}/`;
  if (!workspaceId || workspaceId.startsWith("ws_personal_")) {
    // Preserve the original account-wide personal file area. Other
    // workspaces get a physical R2 subtree.
    return base;
  }
  return `${base}workspaces/${encodeURIComponent(workspaceId)}/`;
}

function fileKey(accountId: string, workspaceId: string, path: string): string {
  return `${workspacePrefix(accountId, workspaceId)}${path}`;
}

function folderKey(accountId: string, workspaceId: string, path: string): string {
  return `${fileKey(accountId, workspaceId, path)}/`;
}

function splitFileExtension(name: string): [string, string] {
  const dot = name.lastIndexOf(".");
  return dot > 0 ? [name.slice(0, dot), name.slice(dot)] : [name, ""];
}

function splitNumericSuffix(stem: string): [string, number] {
  const close = stem.lastIndexOf(")");
  if (close >= 0) {
    const open = stem.lastIndexOf(" (", close);
    if (open >= 0) {
      const digits = stem.slice(open + 2, close);
      if (/^\d+$/.test(digits)) {
        return [stem.slice(0, open), Number(digits) + 1];
      }
    }
  }
  return [stem, 1];
}

async function cloudPathExists(
  bucket: R2Bucket,
  accountId: string,
  workspaceId: string,
  path: string,
): Promise<boolean> {
  const key = fileKey(accountId, workspaceId, path);
  if (await bucket.head(key)) return true;
  if (await bucket.head(`${key}/`)) return true;
  return (await bucket.list({ prefix: `${key}/`, limit: 1 })).objects.length > 0;
}

/** Returns a non-colliding cloud path, preserving the extension for files. */
export async function uniqueCloudPath(
  bucket: R2Bucket,
  accountId: string,
  workspaceId: string,
  path: string,
  isDir = false,
): Promise<string> {
  if (!(await cloudPathExists(bucket, accountId, workspaceId, path))) return path;
  const slash = path.lastIndexOf("/");
  const parent = slash < 0 ? "" : path.slice(0, slash + 1);
  const name = slash < 0 ? path : path.slice(slash + 1);
  const [stem, ext] = isDir ? [name, ""] : splitFileExtension(name);
  const [base, start] = splitNumericSuffix(stem);
  for (let number = start; number < start + 10_000; number += 1) {
    const candidate = `${parent}${base} (${number})${ext}`;
    if (!(await cloudPathExists(bucket, accountId, workspaceId, candidate))) return candidate;
  }
  return `${parent}${base} (${Date.now()})${ext}`;
}
function nameOf(path: string): string {
  return path.slice(path.lastIndexOf("/") + 1);
}

function parentOf(path: string): string {
  const slash = path.lastIndexOf("/");
  return slash < 0 ? "" : path.slice(0, slash);
}

function joinPath(parent: string, name: string): string {
  return parent ? `${parent}/${name}` : name;
}

const MIME_BY_EXTENSION: Record<string, string> = {
  csv: "text/csv",
  gif: "image/gif",
  html: "text/html",
  jpeg: "image/jpeg",
  jpg: "image/jpeg",
  json: "application/json",
  md: "text/markdown",
  mp3: "audio/mpeg",
  mp4: "video/mp4",
  pdf: "application/pdf",
  png: "image/png",
  svg: "image/svg+xml",
  txt: "text/plain",
  webp: "image/webp",
  xls: "application/vnd.ms-excel",
  xlsx: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
  zip: "application/zip",
};

export function contentTypeFor(path: string): string {
  const ext = nameOf(path).split(".").pop()?.toLowerCase() ?? "";
  return MIME_BY_EXTENSION[ext] ?? "application/octet-stream";
}

async function allObjects(bucket: R2Bucket, prefix: string): Promise<R2Object[]> {
  const objects: R2Object[] = [];
  let cursor: string | undefined;
  for (let page = 0; page < 100; page += 1) {
    const listed = await bucket.list({ prefix, cursor, limit: 1000 });
    objects.push(...listed.objects);
    if (!listed.truncated) break;
    cursor = listed.cursor;
    if (!cursor) break;
  }
  return objects;
}

export async function cloudFilesUsage(bucket: R2Bucket, accountId: string): Promise<number> {
  const objects = await allObjects(bucket, `files/${accountId}/`);
  return objects.reduce((sum, object) => sum + (object.size || 0), 0);
}

export async function cloudFilesWorkspaceUsage(
  bucket: R2Bucket,
  accountId: string,
  workspaceId: string,
): Promise<number> {
  const objects = await allObjects(bucket, workspacePrefix(accountId, workspaceId));
  return objects.reduce((sum, object) => sum + (object.size || 0), 0);
}

export async function listCloudFiles(
  bucket: R2Bucket,
  accountId: string,
  workspaceId: string,
  rawPath: string,
  quotaBytes: number,
): Promise<CloudFilesList> {
  const path = normalizeCloudPath(rawPath);
  const root = workspacePrefix(accountId, workspaceId);
  const prefix = path ? `${root}${path}/` : root;
  const entries: CloudFileEntry[] = [];
  const folders = new Set<string>();
  let cursor: string | undefined;
  for (let page = 0; page < 20; page += 1) {
    const listed = await bucket.list({ prefix, delimiter: "/", cursor, limit: 1000 });
    for (const object of listed.objects) {
      const remainder = object.key.slice(prefix.length);
      if (!remainder) continue;
      if (remainder.endsWith("/")) {
        folders.add(remainder.replace(/\/$/, ""));
        continue;
      }
      const name = nameOf(remainder);
      if (!name) continue;
      entries.push({
        name,
        path: joinPath(path, name),
        isDir: false,
        size: object.size,
        updatedMs: object.uploaded.getTime(),
        contentType: object.httpMetadata?.contentType ?? contentTypeFor(name),
      });
    }
    for (const delimited of listed.delimitedPrefixes) {
      const remainder = delimited.slice(prefix.length).replace(/\/$/, "");
      if (remainder) folders.add(remainder);
    }
    if (!listed.truncated) break;
    cursor = listed.cursor;
    if (!cursor) break;
  }
  for (const name of folders) {
    entries.push({
      name,
      path: joinPath(path, name),
      isDir: true,
      size: 0,
      updatedMs: 0,
      contentType: null,
    });
  }
  entries.sort((a, b) => {
    if (a.isDir !== b.isDir) return a.isDir ? -1 : 1;
    return a.name.localeCompare(b.name, undefined, { sensitivity: "base" });
  });
  return {
    path,
    entries,
    usageBytes: await cloudFilesUsage(bucket, accountId),
    quotaBytes,
  };
}

export async function putCloudFile(
  bucket: R2Bucket,
  accountId: string,
  workspaceId: string,
  rawPath: string,
  bytes: ArrayBuffer,
  contentType: string | null,
  quotaBytes: number,
): Promise<CloudFileEntry> {
  const requested = normalizeCloudPath(rawPath);
  if (!requested) {
    throw new CloudError("CLOUD_FILES_INVALID_PATH", "A file path is required.", 400);
  }
  if (bytes.byteLength === 0) {
    throw new CloudError("CLOUD_FILES_EMPTY", "The file is empty.", 400);
  }
  if (bytes.byteLength > MAX_CLOUD_FILE_BYTES) {
    throw new CloudError(
      "CLOUD_FILES_TOO_LARGE",
      `Cloud files are limited to ${Math.floor(MAX_CLOUD_FILE_BYTES / (1024 * 1024))} MB each.`,
      413,
    );
  }
  const path = await uniqueCloudPath(bucket, accountId, workspaceId, requested, false);
  const usage = await cloudFilesUsage(bucket, accountId);
  if (usage + bytes.byteLength > quotaBytes) {
    throw new CloudError("CLOUD_FILES_QUOTA_EXCEEDED", "Cloud file storage is full.", 413);
  }
  const key = fileKey(accountId, workspaceId, path);
  const supplied = (contentType ?? "").split(";")[0].trim().slice(0, 120);
  const safeType =
    !supplied || supplied === "application/octet-stream" ? contentTypeFor(path) : supplied;
  const object = await bucket.put(key, bytes, {
    httpMetadata: { contentType: safeType },
    customMetadata: { path, uploadedAt: String(Date.now()) },
  });
  return {
    name: nameOf(path),
    path,
    isDir: false,
    size: object?.size ?? bytes.byteLength,
    updatedMs: object?.uploaded.getTime() ?? Date.now(),
    contentType: object?.httpMetadata?.contentType ?? safeType,
  };
}

export async function getCloudFile(
  bucket: R2Bucket,
  accountId: string,
  workspaceId: string,
  rawPath: string,
): Promise<{ object: R2ObjectBody; path: string }> {
  const path = normalizeCloudPath(rawPath);
  if (!path) {
    throw new CloudError("CLOUD_FILES_INVALID_PATH", "A file path is required.", 400);
  }
  const object = await bucket.get(fileKey(accountId, workspaceId, path));
  if (!object || path.endsWith("/")) {
    throw new CloudError("CLOUD_FILES_NOT_FOUND", "File not found.", 404);
  }
  return { object, path };
}

export async function deleteCloudPath(
  bucket: R2Bucket,
  accountId: string,
  workspaceId: string,
  rawPath: string,
): Promise<number> {
  const path = normalizeCloudPath(rawPath);
  if (!path) {
    throw new CloudError("CLOUD_FILES_INVALID_PATH", "A file path is required.", 400);
  }
  const key = fileKey(accountId, workspaceId, path);
  const prefix = `${key}/`;
  const objects = (await allObjects(bucket, key)).filter(
    (object) => object.key === key || object.key.startsWith(prefix),
  );
  if (objects.length === 0) {
    throw new CloudError("CLOUD_FILES_NOT_FOUND", "File or folder not found.", 404);
  }
  for (let index = 0; index < objects.length; index += 1000) {
    await bucket.delete(objects.slice(index, index + 1000).map((object) => object.key));
  }
  return objects.length;
}

export async function createCloudFolder(
  bucket: R2Bucket,
  accountId: string,
  workspaceId: string,
  rawPath: string,
): Promise<CloudFileEntry> {
  const requested = normalizeCloudPath(rawPath);
  if (!requested) {
    throw new CloudError("CLOUD_FILES_INVALID_PATH", "A folder path is required.", 400);
  }
  const path = await uniqueCloudPath(bucket, accountId, workspaceId, requested, true);
  await bucket.put(folderKey(accountId, workspaceId, path), new Uint8Array(), {
    customMetadata: { folder: "1" },
  });
  return {
    name: nameOf(path),
    path,
    isDir: true,
    size: 0,
    updatedMs: Date.now(),
    contentType: null,
  };
}

export async function copyCloudPath(
  bucket: R2Bucket,
  accountId: string,
  workspaceId: string,
  rawFrom: string,
  rawTo: string,
): Promise<string> {
  const from = normalizeCloudPath(rawFrom);
  const to = normalizeCloudPath(rawTo);
  if (!from || !to || from === to) {
    throw new CloudError("CLOUD_FILES_INVALID_PATH", "Choose a different destination.", 400);
  }
  if (to.startsWith(`${from}/`)) {
    throw new CloudError("CLOUD_FILES_INVALID_PATH", "A folder cannot copy into itself.", 400);
  }
  const sourceKey = fileKey(accountId, workspaceId, from);
  const sourcePrefix = `${sourceKey}/`;
  const objects = (await allObjects(bucket, sourceKey)).filter(
    (object) => object.key === sourceKey || object.key.startsWith(sourcePrefix),
  );
  if (objects.length === 0) {
    throw new CloudError("CLOUD_FILES_NOT_FOUND", "File or folder not found.", 404);
  }
  const sourceIsDir = !(await bucket.head(sourceKey));
  const destination = await uniqueCloudPath(bucket, accountId, workspaceId, to, sourceIsDir);
  const destinationKey = fileKey(accountId, workspaceId, destination);
  const destinationPrefix = `${destinationKey}/`;
  for (const object of objects) {
    const suffix = object.key === sourceKey ? "" : object.key.slice(sourcePrefix.length);
    const nextKey = suffix ? `${destinationPrefix}${suffix}` : destinationKey;
    const source = await bucket.get(object.key);
    if (!source) continue;
    await bucket.put(nextKey, source.body, {
      httpMetadata: source.httpMetadata,
      customMetadata: source.customMetadata,
    });
  }
  return destination;
}

export async function moveCloudPath(
  bucket: R2Bucket,
  accountId: string,
  workspaceId: string,
  rawFrom: string,
  rawTo: string,
): Promise<string> {
  const from = normalizeCloudPath(rawFrom);
  const to = normalizeCloudPath(rawTo);
  if (!from || !to || from === to) {
    throw new CloudError("CLOUD_FILES_INVALID_PATH", "Choose a different destination.", 400);
  }
  if (to.startsWith(`${from}/`)) {
    throw new CloudError("CLOUD_FILES_INVALID_PATH", "A folder cannot move into itself.", 400);
  }
  const sourceKey = fileKey(accountId, workspaceId, from);
  const sourcePrefix = `${sourceKey}/`;
  const objects = (await allObjects(bucket, sourceKey)).filter(
    (object) => object.key === sourceKey || object.key.startsWith(sourcePrefix),
  );
  if (objects.length === 0) {
    throw new CloudError("CLOUD_FILES_NOT_FOUND", "File or folder not found.", 404);
  }
  const sourceIsDir = !(await bucket.head(sourceKey));
  const destination = await uniqueCloudPath(bucket, accountId, workspaceId, to, sourceIsDir);
  const destinationKey = fileKey(accountId, workspaceId, destination);
  const destinationPrefix = `${destinationKey}/`;
  for (const object of objects) {
    const suffix = object.key === sourceKey ? "" : object.key.slice(sourcePrefix.length);
    const nextKey = suffix ? `${destinationPrefix}${suffix}` : destinationKey;
    const source = await bucket.get(object.key);
    if (!source) continue;
    await bucket.put(nextKey, source.body, {
      httpMetadata: source.httpMetadata,
      customMetadata: source.customMetadata,
    });
  }
  for (let index = 0; index < objects.length; index += 1000) {
    await bucket.delete(objects.slice(index, index + 1000).map((object) => object.key));
  }
  return destination;
}

export function cloudFileParent(path: string): string {
  return parentOf(normalizeCloudPath(path));
}
