/**
 * How the page shows a parameter: its short name, its unit, its place and its step.
 *
 * It holds no rule and no limit. A parameter that this file does not name shows with its own name, in the group
 * `Passes`, so a new operation of the engine needs no change here.
 */

import { human } from '../lib/format';

export type Place = 'cut' | 'feeds' | 'entry' | 'links' | 'geometry' | 'more';

interface Word {
  label?: string;
  unit?: string;
  place?: Place;
  step?: number;
}

const WORDS: Record<string, Word> = {
  stepover: { unit: 'mm', step: 0.05 },
  depth_per_pass: { label: 'Depth per pass', unit: 'mm' },
  depth: { unit: 'mm' },
  direction: {},
  feed_rate: { label: 'Feed rate', unit: 'mm/min', place: 'feeds', step: 10 },
  plunge_rate: { label: 'Plunge rate', unit: 'mm/min', place: 'feeds', step: 10 },
  ramp_feed_rate: { label: 'Ramp rate', unit: 'mm/min', place: 'feeds', step: 10 },
  spindle_rpm: { label: 'Spindle', unit: 'RPM', place: 'feeds', step: 100 },
  stock_offset: { label: 'Beyond the stock', unit: 'mm', step: 0.5 },
  clearing_strategy: { label: 'Strategy' },
  stock_to_leave: { label: 'Stock to leave', unit: 'mm', step: 0.05 },
  stock_to_leave_axial: { label: 'Leave on floor', unit: 'mm', step: 0.05 },
  stock_to_leave_radial: { label: 'Leave on walls', unit: 'mm', step: 0.05 },
  scallop_height: { label: 'Scallop height', unit: 'mm', step: 0.005 },
  tolerance: { unit: 'mm', step: 0.005, place: 'more' },
  slope_from: { label: 'Slope from', unit: '°', step: 1 },
  slope_to: { label: 'Slope to', unit: '°', step: 1 },
  entry_style: { label: 'Entry', place: 'entry' },
  ramp_angle_deg: { label: 'Ramp angle', unit: '°', place: 'entry', step: 0.5 },
  helix_radius_factor: { label: 'Helix radius', unit: '× Ø', place: 'entry', step: 0.05 },
  helix_pitch: { label: 'Helix pitch', unit: 'mm', place: 'entry' },
  entry_clearance_mm: { label: 'Entry clearance', place: 'entry' },
  max_stay_down_distance_mm: { label: 'Stay down within', place: 'links' },
  stay_down_clearance_mm: { label: 'Stay-down clearance', place: 'links' },
  intra_pass_hookup_mm: { label: 'Hookup distance', place: 'links' },
  chain_distance_mm: { label: 'Chain distance', place: 'links' },
  region_ordering: { label: 'Region order', place: 'links' },
  contour_each_level: { label: 'Contour each level' },
  detect_flat_areas: { label: 'Detect flat areas' },
  engagement_measure: { label: 'Engagement measure', place: 'more' },
  min_cutting_radius: { label: 'Smallest cut radius', unit: 'mm', place: 'more' },
  min_region_cut_length_mm: { label: 'Shortest region cut', place: 'more' },
  rest_max_region_area_mm2: { label: 'Rest region area, max', unit: 'mm²', place: 'more', step: 1 },
  rest_max_region_width_mm: { label: 'Rest region width, max', place: 'more' },
  trochoid_cap_mult: { label: 'Trochoid cap', unit: '×', place: 'more' },
  point_spacing: { label: 'Point spacing', unit: 'mm', place: 'more' },
  iso_field: { label: 'Iso field', place: 'more' },
  surface_model_id: { label: 'Surface model', place: 'geometry' },
  keep_within_flute_length: { label: 'Keep in flute length', place: 'more' },
  lateral_offset: { label: 'Lateral offset', unit: 'mm' },
  ramp_angle: { label: 'Ramp angle', unit: '°', step: 0.5 },
  helix_radius: { label: 'Helix radius', unit: 'mm' },
  lead_radius: { label: 'Radius', unit: 'mm' },
  lead_in_feed_rate: { label: 'Lead-in feed rate' },
  lead_out_feed_rate: { label: 'Lead-out feed rate' },
  link_max_distance: { label: 'Longest link', unit: 'mm', step: 0.5 },
  link_feed_rate: { label: 'Link feed rate' },
  optimize_rapid_order: { label: 'Reorder rapids' },
  arc_fitting: { label: 'Arc fitting' },
  arc_tolerance: { label: 'Arc tolerance', unit: 'mm', step: 0.005 },
  segment_merge_tolerance: { label: 'Merge tolerance', unit: 'mm', step: 0.005 },
  feed_optimization: { label: 'Feed optimisation' },
  feed_max_rate: { label: 'Highest feed rate' },
  max_depth_of_cut: { label: 'Deepest cut', unit: 'mm' },
  dogbone_angle: { label: 'Dogbone angle', unit: '°', step: 1 },
  tab_count: { label: 'Tabs for each shape' },
  tab_width: { label: 'Tab width', unit: 'mm' },
  tab_height: { label: 'Tab height', unit: 'mm' },
  tab_points: { label: 'Tabs by hand' },
  max_depth: { unit: 'mm' },
  z_step: { label: 'Depth per level', unit: 'mm' },
  max_stepdown: { label: 'Depth per pass', unit: 'mm' },
  raster_stepover: { label: 'Stepover', unit: 'mm', step: 0.05 },
  offset_stepover: { label: 'Offset step', unit: 'mm', step: 0.05 },
  pitch: { label: 'Depth of a turn', unit: 'mm' },
  peck_depth: { label: 'Peck depth', unit: 'mm' },
  reference_tool_id: { label: 'Reference tool', place: 'geometry' },
};

const UNITS: [RegExp, string][] = [
  [/_mm2$/, 'mm²'],
  [/_mm_min$/, 'mm/min'],
  [/_mm$/, 'mm'],
  [/_deg$|_angle$/, '°'],
  [/_rpm$/, 'RPM'],
  [/_rate$/, 'mm/min'],
  [/_s$/, 's'],
];

export function labelOf(name: string): string {
  return WORDS[name]?.label ?? human(name.replace(/_(mm2|mm_min|mm|deg|rpm)$/, ''));
}

export function unitOf(name: string): string {
  return WORDS[name]?.unit ?? UNITS.find(([r]) => r.test(name))?.[1] ?? '';
}

export function placeOfParam(name: string): Place {
  return WORDS[name]?.place ?? 'cut';
}

export function stepOf(name: string): number {
  return WORDS[name]?.step ?? (unitOf(name) === '°' ? 1 : unitOf(name) === 'mm/min' ? 10 : 0.1);
}

const CHOICES: Record<string, string> = { DiskArea: 'Disk area', LeadingArc: 'Leading arc', zigzag: 'Zigzag', one_way: 'One way' };

export function choiceLabel(value: string): string {
  return CHOICES[value] ?? human(value);
}
