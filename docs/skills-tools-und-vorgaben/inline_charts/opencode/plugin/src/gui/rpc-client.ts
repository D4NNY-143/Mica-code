import { Chart } from "../rpc.js"
import type { GuiContext } from "./save.js"

/**
 * The client side of the server RPC, with the results narrowed in one place.
 *
 * The contract is declared as JSON Schema, which the RPC API documents as `unknown` in TypeScript, so
 * every answer is read field by field here instead of being trusted.
 */

export interface ChartFileInfo {
  readonly name: string
  readonly path: string
  readonly mime: string
  readonly bytes: number
}

export interface StoredFiles {
  readonly directory: string
  readonly files: readonly ChartFileInfo[]
}

function asRecord(value: unknown): Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value) ? (value as Record<string, unknown>) : {}
}

function readStoredFiles(value: unknown): StoredFiles {
  const record = asRecord(value)
  const files = Array.isArray(record.files)
    ? record.files.map(asRecord).map((file) => ({
        name: typeof file.name === "string" ? file.name : "",
        path: typeof file.path === "string" ? file.path : "",
        mime: typeof file.mime === "string" ? file.mime : "",
        bytes: typeof file.bytes === "number" ? file.bytes : 0,
      }))
    : []

  return { directory: typeof record.directory === "string" ? record.directory : "", files }
}

/** Store one rendered artifact beside its source. */
export async function persistRendered(
  ctx: GuiContext,
  input: {
    readonly id: string
    readonly kind: string
    readonly source: string
    readonly format: "svg" | "png"
    readonly data: string
    readonly filename: string
    readonly exportDir: string
  },
): Promise<StoredFiles> {
  return readStoredFiles(await ctx.client.rpc(Chart).persist({ ...input }))
}

/** List the chart files the server has in an export directory. */
export async function describeCharts(ctx: GuiContext, exportDir: string): Promise<StoredFiles> {
  return readStoredFiles(await ctx.client.rpc(Chart).describe({ exportDir }))
}
