/** A single validation finding, shaped so a tool result and the GUI can show it the same way. */
export interface ChartDiagnostic {
  readonly message: string
  /** 1-based line, only when the checker reported one. */
  readonly line?: number
}
