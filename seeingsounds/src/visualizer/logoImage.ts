// The logo picture, loaded once and shared by everything that draws it.
import logoUrl from './ss-logo.webp';

let logo: HTMLImageElement | null = null;

export function logoImage(): HTMLImageElement {
  if (!logo) {
    logo = new Image();
    logo.src = logoUrl;
  }
  return logo;
}
