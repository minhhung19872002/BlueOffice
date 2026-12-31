/** The next step of the zoom buttons and keys: whole tens of percent, as word processors do. */
export function zoomStep(zoom: number, by: 1 | -1): number {
  const tens = Math.round(zoom * 1000) / 100;
  return (by > 0 ? Math.floor(tens) + 1 : Math.ceil(tens) - 1) / 10;
}
