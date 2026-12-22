/** The edits of a person that no MCP tool has. The host names them in `edits.rs`. */

import { host } from '../api/client';
import { act, attempt, type Outcome } from './act';

export type Edit =
  | { edit: 'rename_toolpath'; id: number; name: string }
  | { edit: 'duplicate_toolpath'; id: number }
  | { edit: 'rename_setup'; id: number; name: string }
  | { edit: 'remove_setup'; id: number }
  | { edit: 'setup_two_sided' }
  | { edit: 'setup_models'; id: number; models: number[] }
  | { edit: 'setup_pause_message'; id: number; message: string | null }
  | { edit: 'setup_datum'; id: number; xy: string; z: string; notes: string }
  | { edit: 'duplicate_tool'; id: number }
  | { edit: 'tool'; id: number; name?: string; number?: number; tool_type?: string }
  | { edit: 'machine_limits'; max_feed_mm_min?: number; max_shank_mm?: number }
  | { edit: 'remove_model'; id: number }
  | { edit: 'relink_model'; id: number; path: string }
  | { edit: 'reload_model'; id: number }
  | { edit: 'pin_part_models'; models: number[] | null }
  | { edit: 'machine_preset'; name: string }
  | { edit: 'save_machine'; name: string }
  | { edit: 'save_tool'; id: number; catalog: string }
  | { edit: 'post'; format?: string; safe_z?: number; spindle_rpm?: number; high_feedrate_mode?: boolean; high_feedrate?: number }
  | { edit: 'controller_option'; option: 'waits_for_spindle' | 'mist_output' | 'native_drill_cycles'; value: boolean | null };

export function edit(e: Edit): Promise<Outcome<unknown>> {
  return attempt(() => host.edit(e));
}

/** An act that is an MCP tool. */
edit.tool = (name: string, args: Record<string, unknown>) => act(name, { args });
