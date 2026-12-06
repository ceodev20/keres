declare module "@novnc/novnc" {
  export interface RFBInstance {
    scaleViewport: boolean;
    clipViewport: boolean;
    resizeSession: boolean;
    dragViewport: boolean;
    focusOnClick: boolean;
    viewOnly: boolean;
    addEventListener(type: string, listener: (event: Event) => void): void;
    disconnect(): void;
  }

  export default class RFB implements RFBInstance {
    constructor(
      target: HTMLElement,
      url: string,
      options?: { credentials?: { password?: string } },
    );
    scaleViewport: boolean;
    clipViewport: boolean;
    resizeSession: boolean;
    dragViewport: boolean;
    focusOnClick: boolean;
    viewOnly: boolean;
    addEventListener(type: string, listener: (event: Event) => void): void;
    disconnect(): void;
  }
}
