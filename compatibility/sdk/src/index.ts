export { keres } from "./api.js";
export {
  KeresError,
  ConnectionError,
  TimeoutError,
  UnsupportedCapabilityError,
  PermissionDeniedError,
  TargetClosedError,
  ProfileError,
  ServerBusyError,
} from "./errors.js";
export type { Browser, Context } from "./browser.js";
export { Page, FrameLocator } from "./page.js";
export { Locator } from "./locator.js";
export { expect, KeresExpectationError } from "./expect.js";
export type { ExpectOptions } from "./expect.js";
export type { ConnectOptions } from "./connect.js";
export type { SdkOptions } from "./management.js";
export { keresRequest } from "./management.js";

export { KeresCloudClient, CloudApiError } from "./cloud.js";
export type {
  CloudStatus,
  CloudJob,
  CloudSchedule,
  CloudFileEntry,
  CloudFilesList,
  CloudScheduleInput,
  CloudSyncProfileInput,
  CloudRemoteLogin,
  CloudClientOptions,
} from "./cloud.js";
