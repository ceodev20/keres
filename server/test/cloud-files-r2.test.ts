import { describe, expect, it } from "vitest";

import {
  copyCloudPath,
  createCloudFolder,
  deleteCloudPath,
  listCloudFiles,
  moveCloudPath,
  putCloudFile,
} from "../src/cloud/files.js";

interface Stored {
  bytes: Uint8Array;
  uploaded: Date;
  contentType?: string;
  customMetadata?: Record<string, string>;
}

class FakeBucket {
  readonly objects = new Map<string, Stored>();

  async put(
    key: string,
    value: ArrayBuffer | ArrayBufferView | string | ReadableStream | Blob,
    options?: { httpMetadata?: { contentType?: string }; customMetadata?: Record<string, string> },
  ) {
    let bytes: Uint8Array;
    if (value instanceof ArrayBuffer) bytes = new Uint8Array(value);
    else if (ArrayBuffer.isView(value)) {
      bytes = new Uint8Array(value.buffer, value.byteOffset, value.byteLength);
    } else if (typeof value === "string") bytes = new TextEncoder().encode(value);
    else if (value instanceof Blob) bytes = new Uint8Array(await value.arrayBuffer());
    else bytes = new Uint8Array(await new Response(value).arrayBuffer());
    const stored: Stored = {
      bytes,
      uploaded: new Date(),
      contentType: options?.httpMetadata?.contentType,
      customMetadata: options?.customMetadata,
    };
    this.objects.set(key, stored);
    return this.object(key, stored);
  }

  async head(key: string) {
    const stored = this.objects.get(key);
    return stored ? this.object(key, stored) : null;
  }

  async get(key: string) {
    const stored = this.objects.get(key);
    if (!stored) return null;
    return {
      ...this.object(key, stored),
      body: new Response(stored.bytes).body as ReadableStream,
    };
  }

  async delete(keys: string | string[]) {
    for (const key of Array.isArray(keys) ? keys : [keys]) this.objects.delete(key);
  }

  async list(options: { prefix?: string; delimiter?: string; cursor?: string; limit?: number }) {
    const prefix = options.prefix ?? "";
    const matching = [...this.objects.entries()]
      .filter(([key]) => key.startsWith(prefix))
      .sort(([a], [b]) => a.localeCompare(b));
    const objects: ReturnType<typeof this.object>[] = [];
    const delimitedPrefixes: string[] = [];
    if (options.delimiter) {
      const seen = new Set<string>();
      for (const [key, stored] of matching) {
        const remainder = key.slice(prefix.length);
        const slash = remainder.indexOf(options.delimiter);
        if (slash >= 0) {
          const folderPrefix = `${prefix}${remainder.slice(0, slash + 1)}`;
          if (!seen.has(folderPrefix)) {
            seen.add(folderPrefix);
            delimitedPrefixes.push(folderPrefix);
          }
        } else {
          objects.push(this.object(key, stored));
        }
      }
    } else {
      for (const [key, stored] of matching) objects.push(this.object(key, stored));
    }
    return {
      objects,
      delimitedPrefixes,
      truncated: false,
      cursor: undefined,
    };
  }

  private object(key: string, stored: Stored) {
    return {
      key,
      size: stored.bytes.byteLength,
      uploaded: stored.uploaded,
      httpMetadata: stored.contentType ? { contentType: stored.contentType } : undefined,
      customMetadata: stored.customMetadata,
    };
  }
}

function bytes(text: string): ArrayBuffer {
  return new TextEncoder().encode(text).buffer;
}

describe("cloud files R2 operations", () => {
  it("lists folders and files, creates folders, moves, and deletes", async () => {
    const bucket = new FakeBucket();
    const api = bucket as unknown as R2Bucket;
    await putCloudFile(
      api,
      "acct",
      "ws_personal_test",
      "docs/a.txt",
      bytes("hello"),
      "text/plain",
      1024,
    );
    await putCloudFile(
      api,
      "acct",
      "ws_personal_test",
      "docs/b.txt",
      bytes("world"),
      "text/plain",
      1024,
    );
    await createCloudFolder(api, "acct", "ws_personal_test", "docs/empty");
    expect(
      (await listCloudFiles(api, "acct", "ws_personal_test", "", 1024)).entries[0],
    ).toMatchObject({
      name: "docs",
      isDir: true,
    });
    const docs = await listCloudFiles(api, "acct", "ws_personal_test", "docs", 1024);
    expect(docs.entries.map((entry) => entry.name)).toEqual(["empty", "a.txt", "b.txt"]);
    await moveCloudPath(api, "acct", "ws_personal_test", "docs/a.txt", "docs/renamed.txt");
    expect(bucket.objects.has("files/acct/docs/a.txt")).toBe(false);
    expect(bucket.objects.has("files/acct/docs/renamed.txt")).toBe(true);
    expect(await deleteCloudPath(api, "acct", "ws_personal_test", "docs")).toBeGreaterThan(0);
    expect((await listCloudFiles(api, "acct", "ws_personal_test", "docs", 1024)).entries).toEqual(
      [],
    );
  });

  it("auto-versions colliding uploads, folders, copies, and moves", async () => {
    const bucket = new FakeBucket();
    const api = bucket as unknown as R2Bucket;
    const first = await putCloudFile(
      api,
      "acct",
      "ws_personal_test",
      "docs/report.txt",
      bytes("one"),
      "text/plain",
      4096,
    );
    expect(first.path).toBe("docs/report.txt");
    const second = await putCloudFile(
      api,
      "acct",
      "ws_personal_test",
      "docs/report.txt",
      bytes("two"),
      "text/plain",
      4096,
    );
    expect(second.path).toBe("docs/report (1).txt");
    expect(new TextDecoder().decode(bucket.objects.get("files/acct/docs/report.txt")?.bytes)).toBe(
      "one",
    );

    const folder = await createCloudFolder(api, "acct", "ws_personal_test", "docs");
    expect(folder.path).toBe("docs (1)");
    const copy = await copyCloudPath(
      api,
      "acct",
      "ws_personal_test",
      "docs/report.txt",
      "docs/report (1).txt",
    );
    expect(copy).toBe("docs/report (2).txt");
    const moved = await moveCloudPath(
      api,
      "acct",
      "ws_personal_test",
      "docs/report (1).txt",
      "docs/report (2).txt",
    );
    expect(moved).toBe("docs/report (3).txt");
  });

  it("enforces the account quota", async () => {
    const bucket = new FakeBucket();
    const api = bucket as unknown as R2Bucket;
    await putCloudFile(api, "acct", "ws_personal_test", "one.bin", bytes("1234"), null, 4);
    await expect(
      putCloudFile(api, "acct", "ws_personal_test", "two.bin", bytes("1"), null, 4),
    ).rejects.toMatchObject({
      code: "CLOUD_FILES_QUOTA_EXCEEDED",
    });
  });

  it("does not expose another account's objects", async () => {
    const bucket = new FakeBucket();
    const api = bucket as unknown as R2Bucket;
    await putCloudFile(
      api,
      "account-a",
      "ws_personal_test",
      "secret.txt",
      bytes("a"),
      "text/plain",
      1024,
    );
    expect((await listCloudFiles(api, "account-b", "ws_personal_test", "", 1024)).entries).toEqual(
      [],
    );
  });

  it("isolates non-personal workspaces inside the same account", async () => {
    const bucket = new FakeBucket();
    const api = bucket as unknown as R2Bucket;
    await putCloudFile(api, "acct", "ws_client_a", "secret.txt", bytes("a"), "text/plain", 1024);
    expect((await listCloudFiles(api, "acct", "ws_client_b", "", 1024)).entries).toEqual([]);
    expect((await listCloudFiles(api, "acct", "ws_client_a", "", 1024)).entries).toHaveLength(1);
    expect(bucket.objects.has("files/acct/workspaces/ws_client_a/secret.txt")).toBe(true);
  });
});
