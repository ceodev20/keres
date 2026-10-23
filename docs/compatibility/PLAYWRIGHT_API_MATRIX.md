# Playwright API Coverage Matrix

<!-- GENERATED FILE - run: node scripts/playwright-api-inventory.mjs -->

Playwright **1.64.1** · 64/648 public methods reachable (**9.9%**).

| Surface | Methods |
| --- | --- |
| Stock Playwright client (protocol server) | 20 |
| Keres-native client (@keres/playwright) | 51 |

The oracle is Playwright's own type definitions; the Keres side is scanned from the
shipped client sources and from the protocol server's dispatch table, so a method
counts only when the code that serves it exists. `partial`, `divergent` and
`engine-limited` entries carry a mandatory reason in
`playwright-support-overrides.json`.

| State | Count |
| --- | --- |
| implemented | 64 |
| partial | 0 |
| divergent | 8 |
| engine-limited | 5 |
| missing | 462 |
| out-of-scope | 109 |

## Android (0/4)

> Android device automation is not a browser-runtime concern.

| Method | State | Notes |
| --- | --- | --- |
| `connect` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `devices` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `launchServer` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `setDefaultTimeout` | out-of-scope | Android device automation is not a browser-runtime concern. |

## AndroidDevice (0/31)

> Android device automation is not a browser-runtime concern.

| Method | State | Notes |
| --- | --- | --- |
| `addListener` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `close` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `drag` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `fill` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `fling` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `info` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `installApk` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `launchBrowser` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `longTap` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `model` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `off` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `on` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `once` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `open` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `pinchClose` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `pinchOpen` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `prependListener` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `press` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `push` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `removeListener` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `screenshot` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `scroll` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `serial` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `setDefaultTimeout` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `shell` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `swipe` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `tap` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `wait` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `waitForEvent` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `webView` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `webViews` | out-of-scope | Android device automation is not a browser-runtime concern. |

## AndroidInput (0/5)

> Android device automation is not a browser-runtime concern.

| Method | State | Notes |
| --- | --- | --- |
| `drag` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `press` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `swipe` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `tap` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `type` | out-of-scope | Android device automation is not a browser-runtime concern. |

## AndroidSocket (0/8)

> Android device automation is not a browser-runtime concern.

| Method | State | Notes |
| --- | --- | --- |
| `addListener` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `close` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `off` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `on` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `once` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `prependListener` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `removeListener` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `write` | out-of-scope | Android device automation is not a browser-runtime concern. |

## AndroidWebView (0/9)

> Android device automation is not a browser-runtime concern.

| Method | State | Notes |
| --- | --- | --- |
| `addListener` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `off` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `on` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `once` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `page` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `pid` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `pkg` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `prependListener` | out-of-scope | Android device automation is not a browser-runtime concern. |
| `removeListener` | out-of-scope | Android device automation is not a browser-runtime concern. |

## APIRequest (0/1)

| Method | State | Notes |
| --- | --- | --- |
| `newContext` | missing |  |

## APIRequestContext (0/12)

| Method | State | Notes |
| --- | --- | --- |
| `addCookies` | missing |  |
| `clearCookies` | missing |  |
| `cookies` | missing |  |
| `delete` | missing |  |
| `dispose` | missing |  |
| `fetch` | divergent | Keres does not expose a standalone HTTP client. |
| `get` | missing |  |
| `head` | missing |  |
| `patch` | missing |  |
| `post` | missing |  |
| `put` | missing |  |
| `storageState` | missing |  |

## APIResponse (0/13)

| Method | State | Notes |
| --- | --- | --- |
| `body` | missing |  |
| `dispose` | missing |  |
| `headers` | missing |  |
| `headersArray` | missing |  |
| `json` | missing |  |
| `ok` | missing |  |
| `securityDetails` | missing |  |
| `serverAddr` | missing |  |
| `status` | missing |  |
| `statusText` | missing |  |
| `text` | missing |  |
| `timing` | missing |  |
| `url` | missing |  |

## Browser (3/19)

> The browser is the session's engine. `close()` is refused (Keres owns the lifecycle) and `newContext()` is refused (the profile IS the context).

| Method | State | Notes |
| --- | --- | --- |
| `addListener` | missing |  |
| `bind` | missing |  |
| `browserType` | missing |  |
| `close` | divergent | Closing the browser is Keres' decision. The protocol server refuses it and the session/profile keep running. |
| `isConnected` | missing |  |
| `newBrowserCDPSession` | missing |  |
| `newContext` | divergent | A Keres profile IS the browser context (ADR-012 §6). `browser.newContext()` is refused with an explicit message; Keres never merges two profiles into one context. |
| `off` | missing |  |
| `on` | missing |  |
| `once` | missing |  |
| `prependListener` | missing |  |
| `removeAllListeners` | missing |  |
| `removeListener` | missing |  |
| `startTracing` | missing |  |
| `stopTracing` | missing |  |
| `unbind` | missing |  |

## BrowserContext (3/37)

> One Keres session per context.

| Method | State | Notes |
| --- | --- | --- |
| `addCookies` | missing |  |
| `addInitScript` | missing |  |
| `addListener` | missing |  |
| `backgroundPages` | missing |  |
| `browser` | missing |  |
| `clearCookies` | missing |  |
| `clearPermissions` | missing |  |
| `close` | divergent | The session and profile keep running; Keres closes them through its own surfaces. |
| `exposeBinding` | missing |  |
| `exposeFunction` | missing |  |
| `grantPermissions` | missing |  |
| `isClosed` | missing |  |
| `newCDPSession` | missing |  |
| `off` | missing |  |
| `on` | missing |  |
| `once` | missing |  |
| `prependListener` | missing |  |
| `removeAllListeners` | missing |  |
| `removeListener` | missing |  |
| `route` | missing |  |
| `routeFromHAR` | missing |  |
| `routeWebSocket` | missing |  |
| `serviceWorkers` | missing |  |
| `setDefaultNavigationTimeout` | missing |  |
| `setDefaultTimeout` | missing |  |
| `setExtraHTTPHeaders` | missing |  |
| `setGeolocation` | missing |  |
| `setHTTPCredentials` | missing |  |
| `setOffline` | missing |  |
| `setStorageState` | missing |  |
| `storageState` | missing |  |
| `unroute` | missing |  |
| `unrouteAll` | missing |  |
| `waitForEvent` | missing |  |

## BrowserServer (0/10)

> Playwright server bootstrap; Keres owns the runtime lifecycle.

| Method | State | Notes |
| --- | --- | --- |
| `addListener` | out-of-scope | Playwright server bootstrap; Keres owns the runtime lifecycle. |
| `close` | out-of-scope | Playwright server bootstrap; Keres owns the runtime lifecycle. |
| `kill` | out-of-scope | Playwright server bootstrap; Keres owns the runtime lifecycle. |
| `off` | out-of-scope | Playwright server bootstrap; Keres owns the runtime lifecycle. |
| `on` | out-of-scope | Playwright server bootstrap; Keres owns the runtime lifecycle. |
| `once` | out-of-scope | Playwright server bootstrap; Keres owns the runtime lifecycle. |
| `prependListener` | out-of-scope | Playwright server bootstrap; Keres owns the runtime lifecycle. |
| `process` | out-of-scope | Playwright server bootstrap; Keres owns the runtime lifecycle. |
| `removeListener` | out-of-scope | Playwright server bootstrap; Keres owns the runtime lifecycle. |
| `wsEndpoint` | out-of-scope | Playwright server bootstrap; Keres owns the runtime lifecycle. |

## BrowserType (0/7)

| Method | State | Notes |
| --- | --- | --- |
| `connect` | missing |  |
| `connectOverCDP` | divergent | Raw CDP would bypass Keres' sessions, permissions, and audit. It stays a separate, default-off Developer-access disclosure (ADR-012 §2). |
| `executablePath` | missing |  |
| `launch` | divergent | Keres owns process creation, fingerprint coherence, and profile isolation. The profile you connect with IS the browser you get. |
| `launchPersistentContext` | divergent | Same as `launch`: a Keres profile is already a persistent context. |
| `launchServer` | missing |  |
| `name` | missing |  |

## CDPSession (0/8)

| Method | State | Notes |
| --- | --- | --- |
| `addListener` | missing |  |
| `detach` | missing |  |
| `off` | missing |  |
| `on` | missing |  |
| `once` | missing |  |
| `prependListener` | missing |  |
| `removeListener` | missing |  |
| `send` | divergent | Raw CDP access bypasses Keres' governance. It is only available through the default-off Developer-access disclosure. |

## Clock (0/7)

| Method | State | Notes |
| --- | --- | --- |
| `fastForward` | missing |  |
| `install` | engine-limited | Virtual time is Chromium-only (`Emulation.setVirtualTimePolicy`); BiDi has no equivalent. |
| `pauseAt` | missing |  |
| `resume` | missing |  |
| `runFor` | missing |  |
| `setFixedTime` | missing |  |
| `setSystemTime` | missing |  |

## ConnectOverCDPTransport (0/2)

| Method | State | Notes |
| --- | --- | --- |
| `close` | missing |  |
| `send` | missing |  |

## ConsoleMessage (0/7)

| Method | State | Notes |
| --- | --- | --- |
| `args` | missing |  |
| `location` | missing |  |
| `page` | missing |  |
| `text` | missing |  |
| `timestamp` | missing |  |
| `type` | missing |  |
| `worker` | missing |  |

## Coverage (0/4)

> Chromium-only coverage collection; not part of the Keres automation contract.

| Method | State | Notes |
| --- | --- | --- |
| `startCSSCoverage` | out-of-scope | Chromium-only coverage collection; not part of the Keres automation contract. |
| `startJSCoverage` | out-of-scope | Chromium-only coverage collection; not part of the Keres automation contract. |
| `stopCSSCoverage` | out-of-scope | Chromium-only coverage collection; not part of the Keres automation contract. |
| `stopJSCoverage` | out-of-scope | Chromium-only coverage collection; not part of the Keres automation contract. |

## Credentials (0/4)

> Chromium-only credential state; out of scope for Keres.

| Method | State | Notes |
| --- | --- | --- |
| `create` | out-of-scope | Chromium-only credential state; out of scope for Keres. |
| `delete` | out-of-scope | Chromium-only credential state; out of scope for Keres. |
| `get` | out-of-scope | Chromium-only credential state; out of scope for Keres. |
| `install` | out-of-scope | Chromium-only credential state; out of scope for Keres. |

## Debugger (0/11)

> Playwright debugger extension API; out of scope for Keres.

| Method | State | Notes |
| --- | --- | --- |
| `addListener` | out-of-scope | Playwright debugger extension API; out of scope for Keres. |
| `next` | out-of-scope | Playwright debugger extension API; out of scope for Keres. |
| `off` | out-of-scope | Playwright debugger extension API; out of scope for Keres. |
| `on` | out-of-scope | Playwright debugger extension API; out of scope for Keres. |
| `once` | out-of-scope | Playwright debugger extension API; out of scope for Keres. |
| `pausedDetails` | out-of-scope | Playwright debugger extension API; out of scope for Keres. |
| `prependListener` | out-of-scope | Playwright debugger extension API; out of scope for Keres. |
| `removeListener` | out-of-scope | Playwright debugger extension API; out of scope for Keres. |
| `requestPause` | out-of-scope | Playwright debugger extension API; out of scope for Keres. |
| `resume` | out-of-scope | Playwright debugger extension API; out of scope for Keres. |
| `runTo` | out-of-scope | Playwright debugger extension API; out of scope for Keres. |

## Dialog (0/6)

| Method | State | Notes |
| --- | --- | --- |
| `accept` | missing |  |
| `defaultValue` | missing |  |
| `dismiss` | missing |  |
| `message` | missing |  |
| `page` | missing |  |
| `type` | missing |  |

## Disposable (0/1)

| Method | State | Notes |
| --- | --- | --- |
| `dispose` | missing |  |

## Download (0/9)

| Method | State | Notes |
| --- | --- | --- |
| `cancel` | missing |  |
| `createReadStream` | missing |  |
| `delete` | missing |  |
| `failure` | missing |  |
| `page` | missing |  |
| `path` | missing |  |
| `saveAs` | missing |  |
| `suggestedFilename` | missing |  |
| `url` | missing |  |

## Electron (0/1)

> Electron application automation is not a browser-runtime concern.

| Method | State | Notes |
| --- | --- | --- |
| `launch` | out-of-scope | Electron application automation is not a browser-runtime concern. |

## ElectronApplication (0/15)

> Electron application automation is not a browser-runtime concern.

| Method | State | Notes |
| --- | --- | --- |
| `addListener` | out-of-scope | Electron application automation is not a browser-runtime concern. |
| `browserWindow` | out-of-scope | Electron application automation is not a browser-runtime concern. |
| `close` | out-of-scope | Electron application automation is not a browser-runtime concern. |
| `context` | out-of-scope | Electron application automation is not a browser-runtime concern. |
| `evaluate` | out-of-scope | Electron application automation is not a browser-runtime concern. |
| `evaluateHandle` | out-of-scope | Electron application automation is not a browser-runtime concern. |
| `firstWindow` | out-of-scope | Electron application automation is not a browser-runtime concern. |
| `off` | out-of-scope | Electron application automation is not a browser-runtime concern. |
| `on` | out-of-scope | Electron application automation is not a browser-runtime concern. |
| `once` | out-of-scope | Electron application automation is not a browser-runtime concern. |
| `prependListener` | out-of-scope | Electron application automation is not a browser-runtime concern. |
| `process` | out-of-scope | Electron application automation is not a browser-runtime concern. |
| `removeListener` | out-of-scope | Electron application automation is not a browser-runtime concern. |
| `waitForEvent` | out-of-scope | Electron application automation is not a browser-runtime concern. |
| `windows` | out-of-scope | Electron application automation is not a browser-runtime concern. |

## ElementHandle (0/37)

| Method | State | Notes |
| --- | --- | --- |
| `$` | missing |  |
| `$$` | missing |  |
| `$$eval` | missing |  |
| `$eval` | missing |  |
| `boundingBox` | missing |  |
| `check` | missing |  |
| `click` | missing |  |
| `contentFrame` | missing |  |
| `dblclick` | missing |  |
| `dispatchEvent` | missing |  |
| `fill` | missing |  |
| `focus` | missing |  |
| `getAttribute` | missing |  |
| `hover` | missing |  |
| `innerHTML` | missing |  |
| `innerText` | missing |  |
| `inputValue` | missing |  |
| `isChecked` | missing |  |
| `isDisabled` | missing |  |
| `isEditable` | missing |  |
| `isEnabled` | missing |  |
| `isHidden` | missing |  |
| `isVisible` | missing |  |
| `ownerFrame` | missing |  |
| `press` | missing |  |
| `screenshot` | missing |  |
| `scrollIntoViewIfNeeded` | missing |  |
| `selectOption` | missing |  |
| `selectText` | missing |  |
| `setChecked` | missing |  |
| `setInputFiles` | missing |  |
| `tap` | missing |  |
| `textContent` | missing |  |
| `type` | missing |  |
| `uncheck` | missing |  |
| `waitForElementState` | missing |  |
| `waitForSelector` | missing |  |

## FileChooser (0/4)

| Method | State | Notes |
| --- | --- | --- |
| `element` | missing |  |
| `isMultiple` | missing |  |
| `page` | missing |  |
| `setFiles` | missing |  |

## Frame (5/60)

> The page's main frame.

| Method | State | Notes |
| --- | --- | --- |
| `$` | missing |  |
| `$$` | missing |  |
| `$$eval` | missing |  |
| `$eval` | missing |  |
| `addScriptTag` | missing |  |
| `addStyleTag` | missing |  |
| `check` | missing |  |
| `childFrames` | missing |  |
| `click` | missing |  |
| `dblclick` | missing |  |
| `dispatchEvent` | missing |  |
| `dragAndDrop` | missing |  |
| `evaluate` | missing |  |
| `evaluateHandle` | missing |  |
| `fill` | missing |  |
| `focus` | missing |  |
| `frameElement` | missing |  |
| `frameLocator` | missing |  |
| `getAttribute` | missing |  |
| `getByAltText` | missing |  |
| `getByLabel` | missing |  |
| `getByPlaceholder` | missing |  |
| `getByRole` | missing |  |
| `getByTestId` | missing |  |
| `getByText` | missing |  |
| `getByTitle` | missing |  |
| `hover` | missing |  |
| `innerHTML` | missing |  |
| `innerText` | missing |  |
| `inputValue` | missing |  |
| `isChecked` | missing |  |
| `isDetached` | missing |  |
| `isDisabled` | missing |  |
| `isEditable` | missing |  |
| `isEnabled` | missing |  |
| `isHidden` | missing |  |
| `isVisible` | missing |  |
| `locator` | missing |  |
| `name` | missing |  |
| `page` | missing |  |
| `parentFrame` | missing |  |
| `press` | missing |  |
| `selectOption` | missing |  |
| `setChecked` | missing |  |
| `setContent` | missing |  |
| `setInputFiles` | missing |  |
| `tap` | missing |  |
| `textContent` | missing |  |
| `type` | missing |  |
| `uncheck` | missing |  |
| `url` | missing |  |
| `waitForFunction` | missing |  |
| `waitForLoadState` | missing |  |
| `waitForNavigation` | missing |  |
| `waitForURL` | missing |  |

## FrameLocator (2/13)

| Method | State | Notes |
| --- | --- | --- |
| `first` | missing |  |
| `frameLocator` | missing |  |
| `getByAltText` | missing |  |
| `getByLabel` | missing |  |
| `getByPlaceholder` | missing |  |
| `getByRole` | missing |  |
| `getByTestId` | missing |  |
| `getByTitle` | missing |  |
| `last` | missing |  |
| `nth` | missing |  |
| `owner` | missing |  |

## JSHandle (0/7)

| Method | State | Notes |
| --- | --- | --- |
| `asElement` | missing |  |
| `dispose` | missing |  |
| `evaluate` | missing |  |
| `evaluateHandle` | missing |  |
| `getProperties` | missing |  |
| `getProperty` | missing |  |
| `jsonValue` | missing |  |

## Keyboard (0/5)

| Method | State | Notes |
| --- | --- | --- |
| `down` | missing |  |
| `insertText` | missing |  |
| `press` | missing |  |
| `type` | missing |  |
| `up` | missing |  |

## Locator (23/72)

| Method | State | Notes |
| --- | --- | --- |
| `all` | missing |  |
| `allInnerTexts` | missing |  |
| `allTextContents` | missing |  |
| `and` | missing |  |
| `ariaSnapshot` | missing |  |
| `ariaSnapshotJSON` | missing |  |
| `boundingBox` | missing |  |
| `clear` | missing |  |
| `contentFrame` | missing |  |
| `count` | missing |  |
| `describe` | missing |  |
| `description` | missing |  |
| `dispatchEvent` | missing |  |
| `dragTo` | missing |  |
| `drop` | missing |  |
| `elementHandle` | missing |  |
| `elementHandles` | missing |  |
| `evaluate` | missing |  |
| `evaluateAll` | missing |  |
| `evaluateHandle` | missing |  |
| `filter` | missing |  |
| `first` | missing |  |
| `frameLocator` | missing |  |
| `getByAltText` | missing |  |
| `getByLabel` | missing |  |
| `getByPlaceholder` | missing |  |
| `getByRole` | missing |  |
| `getByTestId` | missing |  |
| `getByText` | missing |  |
| `getByTitle` | missing |  |
| `hideHighlight` | missing |  |
| `highlight` | missing |  |
| `innerText` | missing |  |
| `isDisabled` | missing |  |
| `isHidden` | missing |  |
| `last` | missing |  |
| `locator` | missing |  |
| `normalize` | missing |  |
| `nth` | missing |  |
| `or` | missing |  |
| `page` | missing |  |
| `pressSequentially` | missing |  |
| `selectText` | missing |  |
| `setChecked` | missing |  |
| `tap` | missing |  |
| `toString` | missing |  |
| `visible` | missing |  |
| `waitForFunction` | missing |  |
| `within` | missing |  |

## Logger (0/2)

> Playwright client logging sink; out of scope for Keres.

| Method | State | Notes |
| --- | --- | --- |
| `isEnabled` | out-of-scope | Playwright client logging sink; out of scope for Keres. |
| `log` | out-of-scope | Playwright client logging sink; out of scope for Keres. |

## Mouse (0/6)

| Method | State | Notes |
| --- | --- | --- |
| `click` | missing |  |
| `dblclick` | missing |  |
| `down` | missing |  |
| `move` | missing |  |
| `up` | missing |  |
| `wheel` | missing |  |

## Page (28/108)

> One Keres page per Playwright page.

| Method | State | Notes |
| --- | --- | --- |
| `$$` | missing |  |
| `$$eval` | missing |  |
| `$eval` | missing |  |
| `addInitScript` | missing |  |
| `addListener` | missing |  |
| `addLocatorHandler` | missing |  |
| `addScriptTag` | missing |  |
| `addStyleTag` | missing |  |
| `ariaSnapshot` | missing |  |
| `ariaSnapshotJSON` | missing |  |
| `cancelPickLocator` | missing |  |
| `check` | missing |  |
| `clearConsoleMessages` | missing |  |
| `clearPageErrors` | missing |  |
| `consoleMessages` | missing |  |
| `content` | missing |  |
| `context` | missing |  |
| `dblclick` | missing |  |
| `dispatchEvent` | missing |  |
| `dragAndDrop` | missing |  |
| `emulateMedia` | missing |  |
| `evaluateHandle` | missing |  |
| `exposeBinding` | missing |  |
| `exposeFunction` | missing |  |
| `fill` | missing |  |
| `focus` | missing |  |
| `frame` | missing |  |
| `getAttribute` | missing |  |
| `getByAltText` | missing |  |
| `getByRef` | missing |  |
| `getByTitle` | missing |  |
| `hideHighlight` | missing |  |
| `hover` | missing |  |
| `innerHTML` | missing |  |
| `innerText` | missing |  |
| `inputValue` | missing |  |
| `isChecked` | missing |  |
| `isClosed` | missing |  |
| `isDisabled` | missing |  |
| `isEditable` | missing |  |
| `isEnabled` | missing |  |
| `isHidden` | missing |  |
| `isVisible` | missing |  |
| `mainFrame` | missing |  |
| `off` | missing |  |
| `once` | missing |  |
| `opener` | missing |  |
| `pageErrors` | missing |  |
| `pause` | missing |  |
| `pdf` | engine-limited | Chromium-only (CDP `Page.printToPDF`) and not implemented yet. Gecko and Camoufox have no equivalent. |
| `pickLocator` | missing |  |
| `prependListener` | missing |  |
| `removeAllListeners` | missing |  |
| `removeListener` | missing |  |
| `removeLocatorHandler` | missing |  |
| `requestGC` | missing |  |
| `requests` | missing |  |
| `routeFromHAR` | missing |  |
| `routeWebSocket` | missing |  |
| `selectOption` | missing |  |
| `setChecked` | missing |  |
| `setContent` | missing |  |
| `setDefaultNavigationTimeout` | missing |  |
| `setDefaultTimeout` | missing |  |
| `setExtraHTTPHeaders` | missing |  |
| `setInputFiles` | missing |  |
| `setViewportSize` | missing |  |
| `tap` | missing |  |
| `textContent` | missing |  |
| `type` | missing |  |
| `uncheck` | missing |  |
| `unrouteAll` | missing |  |
| `video` | engine-limited | Chromium-only video recording; Gecko and Camoufox have no equivalent. |
| `viewportSize` | missing |  |
| `waitForEvent` | missing |  |
| `waitForNavigation` | missing |  |
| `waitForRequest` | missing |  |
| `waitForResponse` | missing |  |
| `waitForURL` | missing | The protocol server does not implement `waitForURL` yet; Keres' Automation API has the operation, the protocol mapping is pending. |
| `workers` | missing |  |

## Request (0/20)

| Method | State | Notes |
| --- | --- | --- |
| `allHeaders` | missing |  |
| `existingResponse` | missing |  |
| `failure` | missing |  |
| `frame` | missing |  |
| `headers` | missing |  |
| `headersArray` | missing |  |
| `headerValue` | missing |  |
| `isNavigationRequest` | missing |  |
| `method` | missing |  |
| `postData` | missing |  |
| `postDataBuffer` | missing |  |
| `postDataJSON` | missing |  |
| `redirectedFrom` | missing |  |
| `redirectedTo` | missing |  |
| `resourceType` | missing |  |
| `response` | missing |  |
| `serviceWorker` | missing |  |
| `sizes` | missing |  |
| `timing` | missing |  |
| `url` | missing |  |

## Response (0/19)

| Method | State | Notes |
| --- | --- | --- |
| `allHeaders` | missing |  |
| `body` | missing |  |
| `finished` | missing |  |
| `frame` | missing |  |
| `fromServiceWorker` | missing |  |
| `headers` | missing |  |
| `headersArray` | missing |  |
| `headerValue` | missing |  |
| `headerValues` | missing |  |
| `httpVersion` | missing |  |
| `json` | missing |  |
| `ok` | missing |  |
| `request` | missing |  |
| `securityDetails` | missing |  |
| `serverAddr` | missing |  |
| `status` | missing |  |
| `statusText` | missing |  |
| `text` | missing |  |
| `url` | missing |  |

## Route (0/6)

| Method | State | Notes |
| --- | --- | --- |
| `abort` | missing |  |
| `continue` | missing |  |
| `fallback` | missing |  |
| `fetch` | missing |  |
| `fulfill` | missing |  |
| `request` | missing |  |

## Screencast (0/8)

| Method | State | Notes |
| --- | --- | --- |
| `hideActions` | missing |  |
| `hideOverlays` | missing |  |
| `showActions` | missing |  |
| `showChapter` | missing |  |
| `showOverlay` | missing |  |
| `showOverlays` | missing |  |
| `start` | missing |  |
| `stop` | missing |  |

## Selectors (0/2)

| Method | State | Notes |
| --- | --- | --- |
| `register` | missing | Custom selector engines are not implemented; the built-in engines are. |
| `setTestIdAttribute` | missing | The test-id attribute is fixed to `data-testid`/`data-test-id` in Keres. |

## Touchscreen (0/1)

| Method | State | Notes |
| --- | --- | --- |
| `tap` | missing |  |

## Tracing (0/8)

| Method | State | Notes |
| --- | --- | --- |
| `group` | missing |  |
| `groupEnd` | missing |  |
| `start` | engine-limited | Chromium-only tracing. |
| `startChunk` | missing |  |
| `startHar` | missing |  |
| `stop` | missing |  |
| `stopChunk` | missing |  |
| `stopHar` | missing |  |

## Video (0/3)

| Method | State | Notes |
| --- | --- | --- |
| `delete` | missing |  |
| `path` | engine-limited | Chromium-only video recording. |
| `saveAs` | missing |  |

## WebError (0/3)

> Experimental WebError API; out of scope for Keres.

| Method | State | Notes |
| --- | --- | --- |
| `error` | out-of-scope | Experimental WebError API; out of scope for Keres. |
| `location` | out-of-scope | Experimental WebError API; out of scope for Keres. |
| `page` | out-of-scope | Experimental WebError API; out of scope for Keres. |

## WebMCP (0/2)

> Experimental WebMCP API; out of scope for Keres.

| Method | State | Notes |
| --- | --- | --- |
| `callTool` | out-of-scope | Experimental WebMCP API; out of scope for Keres. |
| `tools` | out-of-scope | Experimental WebMCP API; out of scope for Keres. |

## WebSocket (0/9)

| Method | State | Notes |
| --- | --- | --- |
| `addListener` | missing |  |
| `isClosed` | missing |  |
| `off` | missing |  |
| `on` | missing |  |
| `once` | missing |  |
| `prependListener` | missing |  |
| `removeListener` | missing |  |
| `url` | missing |  |
| `waitForEvent` | missing |  |

## WebSocketRoute (0/7)

| Method | State | Notes |
| --- | --- | --- |
| `close` | missing |  |
| `connectToServer` | missing |  |
| `onClose` | missing |  |
| `onMessage` | missing |  |
| `protocols` | missing |  |
| `send` | missing |  |
| `url` | missing |  |

## WebStorage (0/5)

| Method | State | Notes |
| --- | --- | --- |
| `clear` | missing |  |
| `getItem` | missing |  |
| `items` | missing |  |
| `removeItem` | missing |  |
| `setItem` | missing |  |

## Worker (0/10)

| Method | State | Notes |
| --- | --- | --- |
| `addListener` | missing |  |
| `evaluate` | missing |  |
| `evaluateHandle` | missing |  |
| `off` | missing |  |
| `on` | missing |  |
| `once` | missing |  |
| `prependListener` | missing |  |
| `removeListener` | missing |  |
| `url` | missing |  |
| `waitForEvent` | missing |  |
