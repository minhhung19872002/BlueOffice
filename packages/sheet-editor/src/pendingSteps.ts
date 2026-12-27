/** Counts the steps the engine has not answered yet: what is on screen is ahead of it meanwhile. */
export interface PendingSteps {
  begin(): void;
  /** One step was answered; true when no other is under way. */
  end(): boolean;
  waiting(): boolean;
}

export function pendingSteps(): PendingSteps {
  let open = 0;
  return {
    begin: () => {
      open += 1;
    },
    end: () => {
      open -= 1;
      return open === 0;
    },
    waiting: () => open > 0,
  };
}
