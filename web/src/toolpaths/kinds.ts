/** The operations of the Add menu. The pictures are drawings, and they show no project data. */

export interface Kind {
  kind: string;
  label: string;
  does: string;
  picture: string;
}

export const GROUPS: readonly { title: string; kinds: readonly Kind[] }[] = [
  {
    title: 'Roughing',
    kinds: [
      {
        kind: 'adaptive3d',
        label: 'Adaptive 3D',
        does: 'Removes most of the stock over a 3D surface with a limited load',
        picture:
          '<rect class="pm" x="1" y="1" width="94" height="52" rx="4"/><path class="pc" d="M12.299999999999997 27C12.299999999999997 6 39.6 -0.3000000000000007 60.6 6S90 18.6 83.7 35.4S43.8 52.2 29.099999999999998 45.900000000000006S12.299999999999997 39.6 12.299999999999997 27z"/><path class="pp" d="M15.700000000000003 27C15.700000000000003 8 40.4 2.3000000000000007 59.4 8S86 19.4 80.3 34.6S44.2 49.8 30.900000000000002 44.099999999999994S15.700000000000003 38.4 15.700000000000003 27z"/><path class="pp" d="M22.84 27C22.84 12.2 42.08 7.760000000000002 56.879999999999995 12.2S77.6 21.08 73.16 32.92S45.04 44.76 34.68 40.32S22.84 35.879999999999995 22.84 27z"/><path class="pp" d="M29.98 27C29.98 16.4 43.76 13.219999999999999 54.36 16.4S69.2 22.759999999999998 66.02 31.240000000000002S45.88 39.72 38.46 36.54S29.98 33.36 29.98 27z"/><path class="pp" d="M37.12 27C37.12 20.6 45.44 18.68 51.84 20.6S60.8 24.44 58.88 29.56S46.72 34.68 42.24 32.76S37.12 30.84 37.12 27z"/><path class="pp" d="M43.24 27C43.24 24.2 46.88 23.36 49.68 24.2S53.6 25.88 52.76 28.12S47.44 30.36 45.48 29.52S43.24 28.68 43.24 27z"/>',
      },
    ],
  },
  {
    title: '2D cuts',
    kinds: [
      {
        kind: 'face',
        label: 'Face',
        does: 'Makes the top of the stock flat',
        picture:
          '<path class="pm" d="M1 16H95V49a4 4 0 0 1-4 4H5a4 4 0 0 1-4-4z"/><rect class="pc" x="1" y="8" width="58" height="8"/><path class="opt" d="M40 1h20v15H40z"/><path class="pp" d="M66 20h20l-5 -4M86 20l-5 4"/>',
      },
      {
        kind: 'pocket',
        label: 'Pocket',
        does: 'Removes the material inside a closed shape',
        picture:
          '<rect class="pm" x="1" y="1" width="94" height="52" rx="4"/><path class="pc" d="M18 10H70L80 22V44H18z"/><path class="pp" d="M24 16H67L74 25V38H24zM31 22H63L67 27V32H31z"/>',
      },
      {
        kind: 'profile',
        label: 'Profile',
        does: 'Cuts along the outside or the inside of a shape',
        picture:
          '<rect class="pm" x="1" y="1" width="94" height="52" rx="4"/><path class="pi" d="M18 10H70L80 22V44H18z"/><path class="pp" d="M12 4H73L86 19V50H12z"/><circle class="opt" cx="12" cy="27" r="6"/>',
      },
      {
        kind: 'adaptive',
        label: 'Adaptive 2D',
        does: 'Roughs a closed shape with a constant load',
        picture:
          '<rect class="pm" x="1" y="1" width="94" height="52" rx="4"/><path class="pc" d="M18 10H70L80 22V44H18z"/><path class="pp" d="M25 15c5 6 5 18 0 24M31 15c5 6 5 18 0 24M37 15c5 6 5 18 0 24M43 15c5 6 5 18 0 24M49 15c5 6 5 18 0 24M55 15c5 6 5 18 0 24M61 15c5 6 5 18 0 24M67 15c5 6 5 18 0 24M73 15c5 6 5 18 0 24"/>',
      },
      {
        kind: 'zigzag',
        label: 'Zigzag',
        does: 'Clears a closed shape with straight passes at an angle',
        picture:
          '<rect class="pm" x="1" y="1" width="94" height="52" rx="4"/><path class="pc" d="M18 10H70L80 22V44H18z"/><path class="pp" d="M24 40V18L34 40V14L44 40V14L54 40V14L64 40V14L74 40V24"/>',
      },
      {
        kind: 'chamfer',
        label: 'Chamfer',
        does: 'Bevels the edges with a V-bit',
        picture:
          '<path class="pm" d="M1 26H40L48 34H95V49a4 4 0 0 1-4 4H5a4 4 0 0 1-4-4z"/><path class="pp th" d="M40 26L48 34"/><path class="opt" d="M44 34l10.92 -26h-21.84z"/>',
      },
    ],
  },
  {
    title: 'Finishing',
    kinds: [
      {
        kind: 'drop_cutter',
        label: 'Parallel',
        does: 'Parallel passes that follow the surface',
        picture:
          '<path class="pm" d="M1 40C14 38 18 18 30 18S44 34 54 33S68 10 78 12S90 24 95 25V49a4 4 0 0 1-4 4H5a4 4 0 0 1-4-4z"/><path class="pp" d="M1 40C14 38 18 18 30 18S44 34 54 33S68 10 78 12S90 24 95 25M1 "/><path class="opt" d="M24 2V12a6 6 0 0 0 12 0V2"/>',
      },
      {
        kind: 'waterline',
        label: 'Waterline',
        does: 'Horizontal contours at constant Z levels',
        picture:
          '<rect class="pm" x="1" y="1" width="94" height="52" rx="4"/><path class="pp" d="M12.299999999999997 27C12.299999999999997 6 39.6 -0.3000000000000007 60.6 6S90 18.6 83.7 35.4S43.8 52.2 29.099999999999998 45.900000000000006S12.299999999999997 39.6 12.299999999999997 27z"/><path class="pp" d="M19.44 27C19.44 10.2 41.28 5.16 58.08 10.2S81.6 20.28 76.56 33.72S44.64 47.16 32.88 42.12S19.44 37.08 19.44 27z"/><path class="pp" d="M26.92 27C26.92 14.6 43.04 10.879999999999999 55.44 14.6S72.8 22.04 69.08 31.96S45.52 41.879999999999995 36.84 38.16S26.92 34.44 26.92 27z"/><path class="pp" d="M34.4 27C34.4 19 44.8 16.6 52.8 19S64 23.8 61.6 30.2S46.4 36.6 40.8 34.2S34.4 31.8 34.4 27z"/><path class="pp" d="M41.2 27C41.2 23 46.4 21.8 50.4 23S56 25.4 54.8 28.6S47.2 31.8 44.4 30.6S41.2 29.4 41.2 27z"/>',
      },
      {
        kind: 'pencil',
        label: 'Pencil',
        does: 'Follows the concave edges of the surface',
        picture:
          '<rect class="pm" x="1" y="1" width="94" height="52" rx="4"/><path class="pp th" d="M8 46L30 30L48 34L70 14L90 8M48 34L58 50M30 30L22 8"/>',
      },
      {
        kind: 'scallop',
        label: 'Scallop',
        does: 'The stepover changes to keep one scallop height',
        picture:
          '<rect class="pm" x="1" y="1" width="94" height="52" rx="4"/><path class="pp" d="M7 6H89V48H7zM12 11H84V43H12zM17 16H79V38H17zM22 21H74V33H22zM27 26H69V28H27z"/>',
      },
      {
        kind: 'unified_finish',
        label: 'Unified',
        does: 'Waterline, scallop or raster, by the slope of the surface',
        picture:
          '<rect class="pm" x="1" y="1" width="94" height="52" rx="4"/><path class="pp" d="M27.6 27C27.6 15 43.2 11.4 55.2 15S72 22.2 68.4 31.8S45.6 41.4 37.2 37.8S27.6 34.2 27.6 27z"/><path class="pp" d="M33.72 27C33.72 18.6 44.64 16.08 53.04 18.6S64.8 23.64 62.28 30.36S46.32 37.08 40.44 34.56S33.72 32.04 33.72 27z"/><path class="pp" d="M39.84 27C39.84 22.2 46.08 20.759999999999998 50.88 22.2S57.6 25.08 56.16 28.92S47.04 32.76 43.68 31.32S39.84 29.88 39.84 27z"/><path class="pp" d="M5 8H22M62 8H91M5 16H20M68 16H91M5 24H21M72 24H91M5 32H22M72 32H91M5 40H26M66 40H91M5 48H34M56 48H91"/>',
      },
      {
        kind: 'steep_shallow',
        label: 'Steep and shallow',
        does: 'Waterline on steep areas, raster on shallow areas',
        picture:
          '<rect class="pm" x="1" y="1" width="94" height="52" rx="4"/><path class="pp" d="M46 6H10V48H46M46 12H16V42H46M46 18H22V36H46M46 24H28V30H46"/><path class="pp" d="M50 6H91M50 13H91M50 20H91M50 27H91M50 34H91M50 41H91M50 48H91"/>',
      },
      {
        kind: 'ramp_finish',
        label: 'Ramp',
        does: 'One continuous descent along the contours, with no retract',
        picture:
          '<rect class="pm" x="1" y="1" width="94" height="52" rx="4"/><path class="pp" d="M8 14C30 6 66 6 88 14C88 22 8 20 8 26C8 34 88 30 88 37C88 44 30 46 14 42"/>',
      },
      {
        kind: 'spiral_finish',
        label: 'Spiral',
        does: 'One spiral over the surface, from the centre',
        picture:
          '<rect class="pm" x="1" y="1" width="94" height="52" rx="4"/><path class="pp" d="M48 27L48.6 27.2L48.9 27.6L48.7 28.1L47.9 28.6L46.6 28.8L45.1 28.6L43.6 27.9L42.7 26.8L42.7 25.4L43.7 24.0L45.8 22.9L48.7 22.3L52.0 22.5L55.2 23.5L57.5 25.4L58.5 27.7L57.8 30.3L55.2 32.6L51.2 34.2L46.1 34.8L40.8 34.0L36.2 32.0L33.2 29.0L32.4 25.4L34.2 21.7L38.4 18.6L44.5 16.6L51.8 16.3L58.9 17.6L64.7 20.7L68.2 25.0L68.5 29.9L65.6 34.7L59.5 38.5L51.2 40.6L41.8 40.6L33.0 38.4L26.1 34.2L22.4 28.6L22.7 22.5L27.2 16.7L35.2 12.4L45.8 10.2L57.2 10.6L67.6 13.8L75.3 19.2L79.0 26.1L77.8 33.5L71.7 40.1L61.5 44.9L48.7 47.0L35.3 45.9L23.4 41.8L15.1 35.1L11.7 26.8L14.1 18.3L22.0 10.8L34.4 5.7L49.5 3.9L64.8 5.7"/>',
      },
      {
        kind: 'radial_finish',
        label: 'Radial',
        does: 'Spokes from the centre',
        picture:
          '<rect class="pm" x="1" y="1" width="94" height="52" rx="4"/><path class="pp" d="M53.0 27.0L89.0 27.0M52.6 28.5L85.9 35.8M51.5 29.8L77.0 43.3M49.9 30.7L63.7 48.2M48.0 31.0L48.0 50.0M46.1 30.7L32.3 48.2M44.5 29.8L19.0 43.3M43.4 28.5L10.1 35.8M43.0 27.0L7.0 27.0M43.4 25.5L10.1 18.2M44.5 24.2L19.0 10.7M46.1 23.3L32.3 5.8M48.0 23.0L48.0 4.0M49.9 23.3L63.7 5.8M51.5 24.2L77.0 10.7M52.6 25.5L85.9 18.2"/>',
      },
      {
        kind: 'horizontal_finish',
        label: 'Horizontal',
        does: 'Flat areas only',
        picture:
          '<path class="pm" d="M1 40H20L30 22H52L60 34H74L82 14H95V49a4 4 0 0 1-4 4H5a4 4 0 0 1-4-4z"/><path class="pp th" d="M3 38H20M31 20H51M61 32H73M83 12H93"/>',
      },
    ],
  },
  {
    title: 'Holes',
    kinds: [
      {
        kind: 'drill',
        label: 'Drill',
        does: 'Drills holes at points and at circle centres',
        picture:
          '<rect class="pm" x="1" y="1" width="94" height="52" rx="4"/><circle class="oph" cx="24" cy="16" r="6"/><path class="pp" d="M15 16h18M24 7v18"/><circle class="oph" cx="48" cy="16" r="6"/><path class="pp" d="M39 16h18M48 7v18"/><circle class="oph" cx="72" cy="16" r="6"/><path class="pp" d="M63 16h18M72 7v18"/><circle class="oph" cx="24" cy="38" r="6"/><path class="pp" d="M15 38h18M24 29v18"/><circle class="oph" cx="48" cy="38" r="6"/><path class="pp" d="M39 38h18M48 29v18"/><circle class="oph" cx="72" cy="38" r="6"/><path class="pp" d="M63 38h18M72 29v18"/>',
      },
      {
        kind: 'bore',
        label: 'Bore',
        does: 'Mills a circle to its size with a helix',
        picture:
          '<rect class="pm" x="1" y="1" width="94" height="52" rx="4"/><circle class="oph" cx="48" cy="27" r="20"/><circle class="pp" cx="48" cy="27" r="13"/><circle class="opt" cx="61" cy="27" r="6"/>',
      },
    ],
  },
  {
    title: 'Engraving and inlay',
    kinds: [
      {
        kind: 'v_carve',
        label: 'V-carve',
        does: 'The depth of the V-bit follows the width of the shape',
        picture:
          '<path class="pm" d="M1 18H34L46 42L58 18H95V49a4 4 0 0 1-4 4H5a4 4 0 0 1-4-4z"/><path class="opt" d="M46 42l15.959999999999999 -38h-31.919999999999998z"/>',
      },
      {
        kind: 'inlay',
        label: 'Inlay pocket',
        does: 'The pocket of an inlay',
        picture:
          '<path class="pm" d="M1 18H24L30 36H66L72 18H95V49a4 4 0 0 1-4 4H5a4 4 0 0 1-4-4z"/><path class="pp th" d="M31 34H65"/><path class="opt" d="M31 35l12.6 -30h-25.2z"/>',
      },
      {
        kind: 'inlay_plug',
        label: 'Inlay plug',
        does: 'The plug of an inlay',
        picture:
          '<path class="pm" d="M1 42H24L31 20H65L72 42H95V49a4 4 0 0 1-4 4H5a4 4 0 0 1-4-4z"/><path class="pp th" d="M3 40H24M72 40H93"/><path class="opt" d="M24 41l14.28 -34h-28.56z"/>',
      },
      {
        kind: 'trace',
        label: 'Trace',
        does: 'Follows a line at a constant depth',
        picture:
          '<rect class="pm" x="1" y="1" width="94" height="52" rx="4"/><path class="pp th" d="M8 40C24 8 38 46 52 26S78 8 88 20"/>',
      },
      {
        kind: 'project_curve',
        label: 'Project Curve',
        does: 'Follows a line on the 3D surface',
        picture:
          '<path class="pm" d="M1 40C14 38 18 18 30 18S44 34 54 33S68 10 78 12S90 24 95 25V49a4 4 0 0 1-4 4H5a4 4 0 0 1-4-4z"/><path class="pp th" d="M1 40C14 38 18 18 30 18S44 34 54 33S68 10 78 12S90 24 95 25"/><path class="opt" d="M78 12l5.04 -12h-10.08z"/>',
      },
    ],
  },
];
