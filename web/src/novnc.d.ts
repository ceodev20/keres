declare module "@novnc/novnc" {
  export interface RFBInstance {
    scaleViewport: boolean;
    clipViewport: boolean;
    dragViewport: boolean;
    resizeSession: boolean;
    viewOnly: boolean;
    focusOnClick: boolean;
    focus(): void;
    blur(): void;
    disconnect(): void;
    sendCtrlAltDel(): void;
    clipboardPasteFrom(text: string): void;
    sendKey(keysym: number, code: string, down?: boolean): void;
    addEventListener(type: string, handler: (event: CustomEvent) => void): void;
    removeEventListener(type: string, handler: (event: CustomEvent) => void): void;
  }
  const RFB: new (
    target: HTMLElement,
    url: string,
    options?: Record<string, unknown>,
  ) => RFBInstance;
  export default RFB;
}
