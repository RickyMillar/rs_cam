# Report: rows 15 and 15b, a plain bit reads a plain row, and the rpm of a row that prints none

Brief: `brief_15_series_first.md`, with the lead decisions of 2026-12-24 (scope, and the final list, points 1 to 8).
The tree holds the change. There is no commit. The matrix CSV is blessed (47 cells). The CSV of the FM1 simulation subset is red and **not** blessed. I had no advisor tool, so I made no advisor call.
All figures are for the final form. `raised.md` in this folder holds the raised feeds, grouped by cause.

## Open for the lead

**The bless of the FM1 simulation subset.** The file is red on HEAD too. Row 15 moves 7 cells only. See "The FM1 simulation subset".

## Decided by the lead on 2026-12-25

- **2 mm bull nose, softwood plywood, Profile: accepted by name.** HEAD refuses it. The tree gives 0.1149 mm, 17397 rpm, 3999 mm/min. It is the
  one exception to "a bull nose that refuses on HEAD still refuses". A test in the row 15 sentry holds it.
- **Chip rises in pine and MDF at a size that the plain row does not print: accepted.** My question named 42 cases (39 between printed sizes, 3 pine
  3 mm). With the finishing operations the same kind has 51 distinct cases: 48 at 6, 8, 12 and 18 mm, and the same 3 pine 3 mm 2D Adaptive cases (0.1028 to 0.1801).
- "Hardwood" in point 1 means oak, maple and ipe.
- **Bull nose: option C.** All 38 cases are accepted: 29 falls, 3 rises, 6 new answers. The lookup rule does not change. 15b stays outside bull nose (row 15d).
  - The rises are three Steep and shallow cases at 3.175 mm: oak 0.0235 to 0.1016, **maple 0.0998 to 0.1016, MDF 0.1165 to 0.1524**.
  - Reason for maple and MDF, where HEAD serves a bull nose row (`amana-bull-..-pocket-6350-2f-cr`): the stored bull nose rows are Pocket rows
    from 6.35 mm. The 52-200 row is printed for 3.175 mm and for contour cuts.
  - Reason for oak: HEAD already lets a flat row serve a bull nose, and the HEAD row is a compression row of grade c.
  My earlier statement "only 13 bull nose cases differ" was wrong: my grids did not hold the finishing operations for that shape.
- **The 47 slower 1-flute cases: accepted for the commit.** The table for the operator is in "Slower than HEAD".
- **The p13 test and the matrix CSV: approved.** Both are done, see below.

## What I built

- **Data.** `onsrud_spiral_52.json` (new, 84 rows): series 52-200 from the stored Onsrud sheets. Each row cites its sheet, series and column.
  Two separate readings agree on 60 of 60 printed cells. The note of the hard plywood rows says that the application table does not list the series.
- **Bit type and flutes.** `series::ONSRUD_CATALOGUE_SERIES` gives the bit type of the 60 series from the catalogue text
  (`sources/onsrud_pct19_catalog.txt`). The flute count of 60-000, 60-200 and 60-350 goes from 2 to 3 in the wood files.
- **Series first** (`vendor_lookup::series_first`). For a flat end mill in wood: where the score selects the row of another bit type, the best
  own-series or plain row of the same material that gives a chip takes its place. If none gives a chip, the specialty row serves and the text names its type.
- **Point 1** (`lower_chip_below_the_printed_sizes`). The boundary is form C of the size law: the bit is more than one printed step below the
  smallest printed size. There, the row with the lower chip serves. 2 mm in oak and maple keeps the HEAD row.
- **Row 15b** (`calculator::spindle::raise_row_without_rpm`). A row that prints no rpm keeps its chip. The rpm goes up to the first of: feed
  ceiling, power, machine maximum, stated ceiling, highest printed rpm. The text names the limit and the row.
- **Points 2 and 3** (`highest_printed_rpm`). It reads the same size or larger, with the size tolerance of the lookup. It takes the higher of nominal and maximum.
  Grade c rows, fallback rows and the rows of another specialty series do not count.
- **Points 4 and 6.** A stated ceiling holds over 15b only. 15b applies to flat end mills in wood only.
- **Point 8.** If the power has no figure, the rpm goes up only on a constant-torque spindle, to its rated rpm. The text says it.

## Differences from the brief

- The rule is limited to flat end mills in wood (your ruling; row 15d holds the rest).
- Laminated chipboard and laminated plywood print only 57-200, so no plain row exists there.
- "The programs must stay byte-equal, because Suggest does not run there" is not true for `cli run`. That command makes a draft, and
  the draft runs Suggest. See "Gate programs".
- Correction: `amana-flat-hardwood-contour-3175-2f` is a compression row of grade c. My earlier report called it plain. It serves a 2 mm bit in oak and maple because its chip is lower. The code comment says it.

## All operations

Four grids, 16498 distinct cases, 9653 with an answer on both sides. The first two tables show flat end mills in 7 wood materials, 3 cut directions and
13 sizes. The other grids hold 1 and 3 flutes, the other shapes and two plastics. I did not measure Alignment pin drill: it reads the Drill family, which does not change.

|operation|cases|row id|chip up|chip down|feed up|feed down|new answer|
|---|---|---|---|---|---|---|---|
|profile|270|176|27|131|80|26|3|
|pocket|273|11|0|0|20|0|0|
|adaptive|273|144|9|117|27|18|0|
|rough3d|273|11|0|0|20|0|0|
|zigzag|273|11|0|0|20|0|0|
|face|273|11|0|0|20|0|0|
|trace|273|11|1|0|20|0|0|
|drill|231|0|0|0|0|0|0|

|operation|cases|row id|chip up|chip down|feed up|feed down|new answer|
|---|---|---|---|---|---|---|---|
|waterline|264|170|24|102|51|7|9|
|steep_shallow|270|176|33|131|86|26|3|
|drop_cutter|273|11|1|0|20|0|0|
|ramp_finish|273|11|1|0|20|0|0|
|radial_finish|273|11|1|0|20|0|0|
|horizontal_finish|273|11|1|0|20|0|0|
|project_curve|270|176|33|131|86|26|3|
|bore|273|11|1|0|20|0|0|

- All grids: 745 feeds go up, 184 go down, 205 chips go up. No case loses its answer. No case needs more power than is available, where the power has a figure.
- New answers: 32 flat end mill cases, all at 2 mm, and 7 bull nose cases (6 at 2 and 3 mm, and the 2 mm Profile case).
- Ball nose, tapered ball, V-bit and the plastics: no change.
- A 2-flute up-cut bit reads a specialty row in 11 cases (389 on HEAD): 8 are oak and maple at 2 mm (point 1), 3 are 2D Adaptive at 18 mm in
  birch plywood, softwood plywood and MDF, where no plain row gives a chip.
- 6 mm birch plywood Profile: 3999 mm/min at 11248 rpm, chip 0.1778. The speed condition of the brief holds.
- A feed step of more than a factor 2 between neighbour sizes: 5 cases, and 5 on HEAD. From 12.7 to 18 mm they come from the
  power of the slot (oak, maple), or from the rpm (ipe: no stored row prints an rpm at 18 mm, so the rpm does not go up). Oak and maple
  from 2 to 3 mm come from point 1.

## Slower than HEAD

184 cases: the feed goes down because the chip goes down. Most old chips of the contour group belong to a compression bit.
In 4 cases (pine 3 mm, 1 flute, raster finishes) both rows are plain: HEAD took the plain Freud row at the size of the specialty winner (1/8 in), and the
tree takes the plain Amana row for 3.0 mm. I read this cause from the code; I did not test it separately.
Seconds are for 1 m of cut.

### For the operator: the 47 slower cases with a 1-flute bit

|material, D, operation|new row|chip|rpm|feed|s for 1 m|
|---|---|---|---|---|---|
|birchply, 2, profile|o-plyH-52-200-1_8-sp|0.1245 > 0.0575|16058 > 24000|3999 > 2759|+6.7|
|birchply, 3.175, profile|o-plyH-52-200-1_8-sp|0.1651 > 0.0762|12113 > 18046|3999 > 2750|+6.8|
|birchply, 6, profile|o-plyH-52-200-1_4-sp|0.1852 > 0.0889|9549 > 18000|3537 > 3200|+1.8|
|birchply, 6.35, profile|o-plyH-52-200-1_4-sp|0.1905 > 0.0889|9023 > 18000|3437 > 3200|+1.3|
|birchply, 2, project_curve|o-plyH-52-200-1_8-sp|0.1245 > 0.0575|16058 > 24000|3999 > 2759|+6.7|
|birchply, 3, project_curve|o-plyH-52-200-1_8-sp|0.1623 > 0.0749|12316 > 19099|3999 > 2862|+6.0|
|birchply, 3.175, project_curve|o-plyH-52-200-1_8-sp|0.1651 > 0.0762|12113 > 18046|3999 > 2750|+6.8|
|birchply, 6, project_curve|o-plyH-52-200-1_4-sp|0.1852 > 0.0889|9549 > 18000|3537 > 3200|+1.8|
|birchply, 6.35, project_curve|o-plyH-52-200-1_4-sp|0.1905 > 0.0889|9023 > 18000|3437 > 3200|+1.3|
|birchply, 2, steep_shallow|o-plyH-52-200-1_8-sp|0.1245 > 0.0575|16058 > 24000|3999 > 2759|+6.7|
|birchply, 3, steep_shallow|o-plyH-52-200-1_8-sp|0.1623 > 0.0749|12316 > 19099|3999 > 2862|+6.0|
|birchply, 3.175, steep_shallow|o-plyH-52-200-1_8-sp|0.1651 > 0.0762|12113 > 18046|3999 > 2750|+6.8|
|birchply, 6, steep_shallow|o-plyH-52-200-1_4-sp|0.1852 > 0.0889|9549 > 18000|3537 > 3200|+1.8|
|birchply, 6.35, steep_shallow|o-plyH-52-200-1_4-sp|0.1905 > 0.0889|9023 > 18000|3437 > 3200|+1.3|
|mdf, 2, profile|o-mdf-52-200-1_8-sp|0.1054 > 0.0575|18978 > 24000|3999 > 2759|+6.7|
|mdf, 3.175, profile|o-mdf-52-200-1_8-sp|0.1397 > 0.0762|14316 > 18000|3999 > 2743|+6.9|
|mdf, 2, project_curve|o-mdf-52-200-1_8-sp|0.1054 > 0.0575|18978 > 24000|3999 > 2759|+6.7|
|mdf, 3, project_curve|o-mdf-52-200-1_8-sp|0.1370 > 0.0749|14591 > 18038|3999 > 2703|+7.2|
|mdf, 3.175, project_curve|o-mdf-52-200-1_8-sp|0.1397 > 0.0762|14316 > 18000|3999 > 2743|+6.9|
|mdf, 2, steep_shallow|o-mdf-52-200-1_8-sp|0.1054 > 0.0575|18978 > 24000|3999 > 2759|+6.7|
|mdf, 3, steep_shallow|o-mdf-52-200-1_8-sp|0.1370 > 0.0749|14591 > 18038|3999 > 2703|+7.2|
|mdf, 3.175, steep_shallow|o-mdf-52-200-1_8-sp|0.1397 > 0.0762|14316 > 18000|3999 > 2743|+6.9|
|pine, 3, drop_cutter|a-softwood-pocket-3000-2f-spektra|0.0564 > 0.0467|21221 > 18000|2393 > 1681|+10.6|
|pine, 3, horizontal_finish|a-softwood-pocket-3000-2f-spektra|0.0564 > 0.0467|21221 > 18000|2393 > 1681|+10.6|
|pine, 2, profile|o-softwood-52-200-1_8-sp|0.1057 > 0.0616|18924 > 24000|3999 > 2959|+5.3|
|pine, 3.175, profile|o-softwood-52-200-1_8-sp|0.1401 > 0.0817|14275 > 20051|3999 > 3277|+3.3|
|pine, 2, project_curve|o-softwood-52-200-1_8-sp|0.1057 > 0.0616|18924 > 24000|3999 > 2959|+5.3|
|pine, 3, project_curve|o-softwood-52-200-1_8-sp|0.1353 > 0.0803|14778 > 21221|3999 > 3406|+2.6|
|pine, 3.175, project_curve|o-softwood-52-200-1_8-sp|0.1401 > 0.0817|14275 > 20051|3999 > 3277|+3.3|
|pine, 3, radial_finish|a-softwood-pocket-3000-2f-spektra|0.0564 > 0.0467|21221 > 18000|2393 > 1681|+10.6|
|pine, 3, ramp_finish|a-softwood-pocket-3000-2f-spektra|0.0564 > 0.0467|21221 > 18000|2393 > 1681|+10.6|
|pine, 2, steep_shallow|o-softwood-52-200-1_8-sp|0.1057 > 0.0616|18924 > 24000|3999 > 2959|+5.3|
|pine, 3, steep_shallow|o-softwood-52-200-1_8-sp|0.1353 > 0.0803|14778 > 21221|3999 > 3406|+2.6|
|pine, 3.175, steep_shallow|o-softwood-52-200-1_8-sp|0.1401 > 0.0817|14275 > 20051|3999 > 3277|+3.3|
|softply, 3.175, profile|o-plyS-52-200-1_8-sp|0.1651 > 0.0762|12113 > 18046|3999 > 2750|+6.8|
|softply, 6, profile|o-plyS-52-200-1_4-sp|0.2205 > 0.0889|9068 > 18000|3999 > 3200|+3.7|
|softply, 6.35, profile|o-plyS-52-200-1_4-sp|0.2286 > 0.0889|8748 > 18000|3999 > 3200|+3.7|
|softply, 3, project_curve|o-plyS-52-200-1_8-sp|0.1623 > 0.0749|12316 > 19099|3999 > 2862|+6.0|
|softply, 3.175, project_curve|o-plyS-52-200-1_8-sp|0.1651 > 0.0762|12113 > 18046|3999 > 2750|+6.8|
|softply, 6, project_curve|o-plyS-52-200-1_4-sp|0.2205 > 0.0889|9068 > 18000|3999 > 3200|+3.7|
|softply, 6.35, project_curve|o-plyS-52-200-1_4-sp|0.2286 > 0.0889|8748 > 18000|3999 > 3200|+3.7|
|softply, 8, project_curve|o-plyS-52-200-5_16-sp|0.2513 > 0.0894|7162 > 18000|3600 > 3218|+2.0|
|softply, 3, steep_shallow|o-plyS-52-200-1_8-sp|0.1623 > 0.0749|12316 > 19099|3999 > 2862|+6.0|
|softply, 3.175, steep_shallow|o-plyS-52-200-1_8-sp|0.1651 > 0.0762|12113 > 18046|3999 > 2750|+6.8|
|softply, 6, steep_shallow|o-plyS-52-200-1_4-sp|0.2205 > 0.0889|9068 > 18000|3999 > 3200|+3.7|
|softply, 6.35, steep_shallow|o-plyS-52-200-1_4-sp|0.2286 > 0.0889|8748 > 18000|3999 > 3200|+3.7|
|softply, 8, steep_shallow|o-plyS-52-200-5_16-sp|0.2513 > 0.0894|7162 > 18000|3600 > 3218|+2.0|

### All 184 slower cases, by group

Contour group: Profile, Project curve, Steep and shallow.

|bit|material|operation|sizes, mm|cases|chip factor|s for 1 m|
|---|---|---|---|---|---|---|
|1 flute|birchply|Contour group|2, 3, 3.175, 6, 6.35|14|0.46 to 0.48|+1.3 to +6.8|
|1 flute|ipe|Contour group|2, 3, 3.175|8|0.36|+28.5 to +32.3|
|1 flute|ipe|Waterline|2, 3, 3.175|3|0.36|+11.7 to +15.5|
|1 flute|mdf|Contour group|2, 3, 3.175|8|0.55|+6.7 to +7.2|
|1 flute|pine|Contour group|2, 3, 3.175|8|0.58 to 0.59|+2.6 to +5.3|
|1 flute|pine|raster finishes|3|4|0.83|+10.6|
|1 flute|softply|Contour group|3, 3.175, 6, 6.35, 8|13|0.36 to 0.46|+2.0 to +6.8|
|2 flutes|birchply|Contour group|18|9|0.76|+4.7|
|2 flutes|ipe|2D Adaptive|3.5, 4, 18|9|0.55 to 0.97|+0.5 to +12.8|
|2 flutes|ipe|Contour group|2, 3, 3.175, 3.5, 4, 5, 8|42|0.33 to 0.38|+1.9 to +10.4|
|2 flutes|ipe|Waterline|2, 3.5, 4|7|0.33 to 0.36|+0.2|
|2 flutes|maple|2D Adaptive|18|3|0.83|+3.1|
|2 flutes|maple|Contour group|4|9|0.33|+1.2|
|2 flutes|oak|2D Adaptive|18|3|0.83|+3.1|
|2 flutes|oak|Contour group|4|9|0.33|+1.2|
|2 flutes|pine|2D Adaptive|18|3|0.92|+1.3|
|2 flutes|softply|Contour group|18|9|0.76|+4.7|
|3 flutes|ipe|Contour group|2, 3.175|6|0.36|+0.3 to +1.9|
|bull nose|birchply|Contour group|6, 6.35, 8, 12.7|7|0.53 to 0.69|+2.7 to +8.4|
|bull nose|ipe|Contour group|3, 3.175|3|0.36|+7.3 to +7.9|
|bull nose|softply|Contour group|6, 6.35, 8, 12.7|7|0.53 to 0.69|+2.7 to +8.4|

## The 18 Profile cases that lose their own row

No old row is printed for both the size and the material. Case 11 is printed for the size, but for hard plywood.

|#|material, bit, D|old row|new row|old row printed for|chip|rpm|feed|s for 1 m|
|---|---|---|---|---|---|---|---|---|
|1|oak, down_cut, 8|o-hardwood-60-200-3_8-finish|o-hardwood-52-200-5_16-sp|9.525 mm, grade b|0.1664 > 0.1534|7958 > 13036|2648 > 3999|-7.7|
|2|oak, compression, 4|o-hardwood-60-100mw-3_16-finish|o-hardwood-52-200-5_32-sp|4.7625 mm, grade b|0.3073 > 0.1026|6508 > 18000|3999 > 3692|+1.2|
|3|oak, compression, 8|o-hardwood-60-100mw-3_8-finish|o-hardwood-52-200-5_16-sp|9.525 mm, grade b|0.4092 > 0.1534|6000 > 13036|4000 > 3999|+0.0|
|4|maple, down_cut, 8|o-hardwood-60-200-3_8-finish|o-hardwood-52-200-5_16-sp|9.525 mm, grade b|0.1664 > 0.1534|7958 > 13036|2648 > 3999|-7.7|
|5|maple, compression, 4|o-hardwood-60-100mw-3_16-finish|o-hardwood-52-200-5_32-sp|4.7625 mm, grade b|0.3073 > 0.1026|6508 > 18000|3999 > 3692|+1.2|
|6|maple, compression, 8|o-hardwood-60-100mw-3_8-finish|o-hardwood-52-200-5_16-sp|9.525 mm, grade b|0.4092 > 0.1534|6000 > 13036|4000 > 3999|+0.0|
|7|pine, down_cut, 8|o-softwood-60-200-3_8-finish|o-softwood-52-200-5_16-sp|9.525 mm, grade b|0.1530 > 0.1877|7958 > 10652|2434 > 3999|-9.6|
|8|pine, compression, 4|o-softwood-60-100mw-3_16-finish|o-softwood-52-200-5_32-sp|4.7625 mm, grade b|0.3059 > 0.1634|6537 > 12236|3999 > 3999|+0.0|
|9|pine, compression, 12.7|a-softwood-contour-12000-2f|o-softwood-52-200-1_2-sp|12.0 mm, grade c|0.0619 > 0.2335|12000 > 8565|1484 > 3999|-25.4|
|10|softply, compression, 3|o-plyH-60-100mw-1_8-finish|o-plyS-52-200-1_8-sp|3.175 mm, grade a|0.3248 > 0.1499|6158 > 13346|3999 > 3999|+0.0|
|11|softply, compression, 3.175|o-plyH-60-100mw-1_8-finish|o-plyS-52-200-1_8-sp|this size, hard plywood, grade a|0.3302 > 0.1524|6056 > 13123|3999 > 3999|+0.0|
|12|softply, compression, 3.5|o-plyS-60-100mw-3_16-finish|o-plyS-52-200-1_8-sp|4.7625 mm, grade a|0.3157 > 0.1524|6334 > 13123|3999 > 3999|+0.0|
|13|mdf, down_cut, 8|o-mdf-60-200-3_8-finish|o-mdf-52-200-5_16-sp|9.525 mm, grade b|0.1409 > 0.1788|6764 > 11184|1906 > 3999|-16.5|
|14|mdf, compression, 4|o-mdf-60-100mw-3_16-finish|o-mdf-52-200-5_32-sp|4.7625 mm, grade b|0.2794 > 0.1534|7158 > 13036|3999 > 3999|+0.0|
|15|mdf, compression, 8|o-mdf-60-100mw-3_8-finish|o-mdf-52-200-5_16-sp|9.525 mm, grade b|0.3699 > 0.1788|6000 > 11184|4000 > 3999|+0.0|
|16|ipe, down_cut, 8|o-hardwood-60-200-3_8-finish|o-hardwood-52-200-5_16-sp|9.525 mm, grade b|0.1069 > 0.0986|7958 > 18000|1702 > 3549|-18.3|
|17|ipe, compression, 4|o-hardwood-60-100mw-3_16-finish|o-hardwood-52-200-5_32-sp|4.7625 mm, grade b|0.1975 > 0.0659|10126 > 18000|3999 > 2373|+10.3|
|18|ipe, compression, 8|o-hardwood-60-100mw-3_8-finish|o-hardwood-52-200-5_16-sp|9.525 mm, grade b|0.2630 > 0.0986|7605 > 18000|3999 > 3549|+1.9|

## Bull nose cases that change (all accepted)

The first 13 cases:

|Case|Chip|Feed|
|---|---|---|
|oak 3.175 2D Adaptive|0.114, same|3999, same|
|birch plywood Profile 2; 3.175|0.249 to 0.1149; 0.3302 to 0.1524|3999, same|
|birch plywood Profile 6; 6.35; 12.7|0.3333 to 0.1778; 0.1778; 0.2286|4000 to 3395; 3208; 2743|
|softwood plywood Profile 2|no answer to 0.1149|no answer to 3999|
|softwood plywood Profile 3.175|0.3302 to 0.1524|3999, same|
|softwood plywood Profile 6; 6.35; 12.7|0.3333 to 0.1778; 0.1778; 0.2286|4000 to 3395; 3208; 2743|
|ipe 3.175 Profile|0.1795 to 0.0653|3999 to 2618|
|ipe 3.175 2D Adaptive|0.0733, same|2638 to 2939|

The other 38 cases:

|material, D, operation|new row|chip|rpm|feed|
|---|---|---|---|---|
|birchply, 2, steep_shallow|o-plyH-52-200-1_8-sp|0.2490 > 0.1149|8029 > 17397|3999 > 3999|
|birchply, 3, steep_shallow|o-plyH-52-200-1_8-sp|0.3247 > 0.1498|6158 > 13346|3999 > 3999|
|birchply, 3.175, steep_shallow|o-plyH-52-200-1_8-sp|0.3302 > 0.1524|6056 > 13123|3999 > 3999|
|birchply, 6, steep_shallow|o-plyH-52-200-1_4-sp|0.3333 > 0.1778|6000 > 9549|4000 > 3395|
|birchply, 6.35, steep_shallow|o-plyH-52-200-1_4-sp|0.3333 > 0.1778|6000 > 9023|4000 > 3208|
|birchply, 8, steep_shallow|o-plyH-52-200-5_16-sp|0.3333 > 0.1788|6000 > 7162|4000 > 2561|
|birchply, 12.7, steep_shallow|o-plyH-52-200-1_2-sp|0.3333 > 0.2286|6000 > 6000|4000 > 2743|
|birchply, 3, waterline|o-plyH-52-200-1_8-sp|0.3333 > 0.2486|6000 > 8043|4000 > 3999|
|birchply, 3.175, waterline|o-plyH-52-200-1_8-sp|0.3333 > 0.2528|6000 > 7909|4000 > 3999|
|birchply, 6, waterline|o-plyH-52-200-1_4-sp|0.3333 > 0.2963|6000 > 6749|4000 > 3999|
|birchply, 6.35, waterline|o-plyH-52-200-1_4-sp|0.3333 > 0.2963|6000 > 6749|4000 > 3999|
|birchply, 8, waterline|o-plyH-52-200-3_8-sp|0.3333 > 0.2980|6000 > 6710|4000 > 3999|
|birchply, 12.7, waterline|o-plyH-52-200-1_2-sp|0.3333 > 0.3333|6000 > 6000|4000 > 4000|
|ipe, 3, steep_shallow|o-hardwood-52-200-1_8-sp|0.1755 > 0.0635|11394 > 21221|3999 > 2693|
|ipe, 3.175, steep_shallow|o-hardwood-52-200-1_8-sp|0.1795 > 0.0653|11137 > 20051|3999 > 2618|
|ipe, 3, waterline|o-hardwood-52-200-1_8-sp|none > 0.1053|none > 18994|none > 3999|
|ipe, 3.175, waterline|o-hardwood-52-200-1_8-sp|0.2979 > 0.1083|6712 > 18459|3999 > 3999|
|maple, 3, steep_shallow|o-hardwood-52-200-1_8-sp|none > 0.0987|none > 20255|none > 3999|
|maple, 3.175, steep_shallow|o-hardwood-52-200-1_8-sp|0.0998 > 0.1016|18000 > 19685|3594 > 3999|
|mdf, 3, steep_shallow|o-mdf-52-200-1_8-sp|none > 0.1498|none > 13346|none > 3999|
|mdf, 3.175, steep_shallow|o-mdf-52-200-1_8-sp|0.1165 > 0.1524|17168 > 13123|3999 > 3999|
|oak, 3, steep_shallow|o-hardwood-52-200-1_8-sp|none > 0.0987|none > 20255|none > 3999|
|oak, 3.175, steep_shallow|o-hardwood-52-200-1_8-sp|0.0235 > 0.1016|21000 > 19685|985 > 3999|
|pine, 3, steep_shallow|o-softwood-52-200-1_8-sp|none > 0.1605|none > 12457|none > 3999|
|pine, 3.175, steep_shallow|o-softwood-52-200-1_8-sp|0.2802 > 0.1634|7137 > 12236|3999 > 3999|
|softply, 2, steep_shallow|o-plyS-52-200-1_8-sp|none > 0.1149|none > 17397|none > 3999|
|softply, 3, steep_shallow|o-plyS-52-200-1_8-sp|0.3247 > 0.1498|6158 > 13346|3999 > 3999|
|softply, 3.175, steep_shallow|o-plyS-52-200-1_8-sp|0.3302 > 0.1524|6056 > 13123|3999 > 3999|
|softply, 6, steep_shallow|o-plyS-52-200-1_4-sp|0.3333 > 0.1778|6000 > 9549|4000 > 3395|
|softply, 6.35, steep_shallow|o-plyS-52-200-1_4-sp|0.3333 > 0.1778|6000 > 9023|4000 > 3208|
|softply, 8, steep_shallow|o-plyS-52-200-5_16-sp|0.3333 > 0.1788|6000 > 7162|4000 > 2561|
|softply, 12.7, steep_shallow|o-plyS-52-200-1_2-sp|0.3333 > 0.2286|6000 > 6000|4000 > 2743|
|softply, 3, waterline|o-plyS-52-200-1_8-sp|0.3333 > 0.2486|6000 > 8043|4000 > 3999|
|softply, 3.175, waterline|o-plyS-52-200-1_8-sp|0.3333 > 0.2528|6000 > 7909|4000 > 3999|
|softply, 6, waterline|o-plyS-52-200-1_4-sp|0.3333 > 0.2963|6000 > 6749|4000 > 3999|
|softply, 6.35, waterline|o-plyS-52-200-1_4-sp|0.3333 > 0.2963|6000 > 6749|4000 > 3999|
|softply, 8, waterline|o-plyS-52-200-3_8-sp|0.3333 > 0.2980|6000 > 6710|4000 > 3999|
|softply, 12.7, waterline|o-plyS-52-200-1_2-sp|0.3333 > 0.3333|6000 > 6000|4000 > 4000|

## Gate programs

`speed_gate.py` has 20 programs. rivmap100 and the wanaka short copy are extra.

|Programs|Result|
|---|---|
|rivmap100, wanaka short copy|byte-equal|
|16 of the 20 gate programs|byte-equal|
|`profile_star`, `profile_wave`, `profile_dense`, `steep_shallow`|one line differs: `M3 S10610` to `M3 S10416`|

The total time is 11989 s on both sides, and no program changes its time. No warning comes or goes.
The row of the four programs: `onsrud-softwood-60-200-1_4-finish` (down-cut) goes to `onsrud-softwood-52-200-1_4-singlepass`.
The program states the feed, 2000 mm/min. So the feed is equal, and the chip goes from 0.0943 to 0.0960 mm. Suggest itself goes from 3165 to 3999 mm/min.

## Injections

|Injection|Red|
|---|---|
|1: point 1 off; a constant-power spindle goes up|row 15: 1 test; 15b: 1 test|
|2: smaller sizes count; 15b outside its scope|15b: 2 tests|
|3: series first off; the rated rpm is no limit|row 15: 1 test; 15b red|
|4: scope of the lookup off; chip x1.01|row 15: 1 test (bull nose and plastic); 15b: 2 tests|
|5: strict rank, rpm of another specialty series, ceiling ignored, plastic flute counts|row 15: 3 tests; 15b red|
|6: a bull nose cannot read a 52-200 row|row 15: 1 test (the 2 mm bull nose)|

I restored each file from a copy and compared it. I ran 4 and 6 again on 2026-12-25, after the last edits. Injections 1, 2, 3 and 5 ran before them; the last edits are one code comment and test files.

## Changed tests (approved by name)

|Test|Old|New|Reason|
|---|---|---|---|
|`test_embedded_loads_all_observations`|567|651|84 new rows|
|`a_tie_takes_the_lower_chip_and_names_both_rows_q3`|embedded store|a copy of the store with a constructed tie|see below|
|`the_plain_row_goes_before_the_tie_of_two_specialty_rows_q3` (new)|-|`onsrud-hardwood-52-200-1_4-singlepass`|the row that the embedded store gives now|
|`a_winner_outside_the_band_.._p23c`|Profile, 3.175 mm, white oak|Pocket, 3.0 mm, ipe|the old cell now has an exact member as winner|
|`the_spindle_power_binds_.._k2b`|depth 15.0, stepover 8.0|depth 18.0, stepover 10.0|the plain row has a lower chip than the rougher row|
|p13, number of groups|33|38|5 new groups of series 52-200|
|p13, slope|0.5701|0.5067|the same|
|p13, band|(1.103, 1.752)|(1.123, 1.831)|the four ratios at the new slope|
|`matrix_2026-09-23.csv`|-|47 rows|the matrix section below|
|`mcp_wire_surface.json`|two lines|two lines|the texts of `match_chart` and `rpm_ceiling`, below|

- **q3, please look at this one.** The store has no tie for this cell now. The tie on HEAD came from the wrong flute count 2 of the 60-200 row; the
  catalogue prints 3 (page 54). So the test removes the 52-200 rows from a copy and gives the 60-200 row two flutes again. All old
  assertions stay, and the lower chip wins.
- **k2b margin.** `Power` binds at 16.32 mm depth. That is 1.68 mm below the stated depth, and 1.01 mm below the next limit (`VendorDepthTable`, 17.33 mm).
- Match arms only, no value: `every_rpm_cap_is_a_named_limit_p21.rs`, `_litmatrix_rpm_only_lut_chipload.rs`.

The MCP texts (snapshot, `rs_cam_mcp/src/server.rs`, and the same words in the tool description of `set_spindle_strategy`). No other snapshot line changes:

```
- Use the chart RPM of the vendor row as written.
+ Use the chart RPM of the vendor row; a row that prints none (flat end mill
+ in wood) holds its chip and rises to the first limit.

- Feeds contract P21b: the operator's RPM ceiling of the constant-chip strategy (`[job.post] spindle_rpm_ceiling`). `null` or omitted:
-   no ceiling: the RPM does not rise above the chart RPM, and a row that prints no RPM refuses. Zero refuses; a value above the
-   spindle maximum warns.
+ Feeds contract P21b: the operator's RPM ceiling (`[job.post] spindle_rpm_ceiling`). It limits the RPM of `constant_chip`, and the RPM
+   of a row that prints none under `match_chart`. `null` or omitted: no ceiling; then `constant_chip` does not rise above the chart
+   RPM and refuses a row that prints no RPM. Zero refuses; a value above the spindle maximum warns.
```

The same two corrections are in the hover texts of `ui/properties/feeds_speeds.rs` and in the help of `--spindle-strategy` and
`--spindle-rpm-ceiling` in `rs_cam_cli/src/main.rs`.

## The p13 test

- The slope comes from the vendor rows in the store. Series 52-200 adds 5 groups. The lead recomputed it: without 52-200 the store gives 33 groups and 0.5701 again.
- The four ratios are 1.1237, 1.3757, 1.1730 and 1.8300. `ratio > 1.0` stays. Only this test uses the slope; the product code does not.
- The history comment stays, with the step of row 15 added.

## The matrix CSV (blessed)

1000 cells, 47 changed cells (777 fields), no change of status. The blessed file is byte-equal to the walk that I compared. The matrix holds wood materials only.

|Shape|Operation|Cells|Cause|
|---|---|---|---|
|flat end mill|Profile, Project curve, Steep and shallow, Waterline|8 each|a 52-200 row serves; the rpm comes from 15b|
|flat end mill|2D Adaptive|4|band members and text only|
|bull nose|Profile, Waterline|2 each|hard plywood, the chip falls|
|bull nose|Steep and shallow|5|2 falls (hard plywood), 3 rises at 3.175 mm|
|bull nose|2D Adaptive|2|band text only|

- No cell of a ball nose, a V-bit or a taper changes. So your condition holds: outside flat end mills only bull nose cells change.
- The 3 rises: hardwood 0.0999 to 0.1016, MDF 0.1165 to 0.1524, softwood 0.1331 to 0.1778. They are accepted.
- One flat end mill feed falls outside plywood: 6 mm hardwood Project curve, 3165 to 2993 mm/min, because the chip falls and the rpm does not go up.

## The FM1 simulation subset (red, not blessed)

The subset ran in 142 s: 35 cells run, 0 errors, 3 left out. 19 cells change, 90 fields. No cell changes its status.

|Group|Cells (all 6 mm)|What changes|
|---|---|---|
|In the 47 cells (7)|flat Profile softwood, hardwood, MDF, hard plywood; bull nose Profile hard plywood; flat Waterline softwood, hardwood|rpm, feed or depth, and the loads that follow|
|Not in the 47 cells (12)|bull nose Pocket hardwood, MDF; bull nose 2D Adaptive softwood, hardwood, MDF; flat 3D Finish softwood, hardwood; ball nose 3D Finish softwood; ball nose and tapered ball Scallop softwood, hardwood|rpm, feed and depth per pass are equal; only the simulated depth, loads and findings change|

The 7 cells:

|Cell|rpm|feed|depth per pass|peak force, N|peak deflection, mm|
|---|---|---|---|---|---|
|flat Profile softwood|10610 > 10416|3165 > 3999|5.3889 > 4.4380|17.72 > 15.87|0.0034 > 0.0032|
|flat Profile hardwood|10610 > 14179|3165 > 3999|3.0574 > 3.1772|23.25 > 20.43|0.0048 > 0.0042|
|flat Profile MDF|9019 > 11248|2253 > 3999|5.1587 > 4.1149|23.08 > 18.71|0.0045 > 0.0037|
|flat and bull nose Profile, hard plywood|8000 > 9549|4000 > 3395|same|no figure|no figure|
|flat Waterline softwood|8043 > 8000|3999 > 4000|same|43.79 > 47.17|0.0077 > 0.0083|
|flat Waterline hardwood|8043 > 8507|3999, same|same|73.38 > 70.82|0.0128 > 0.0124|

- **Vendor depth findings.** 9 cells get one. `load.vendor_depth.exceeds` (Critical) comes in 7: the 2 flat Waterline cells, the 4 Scallop cells
  and the ball nose 3D Finish softwood cell. `load.vendor_depth.within` comes in the 2 flat 3D Finish cells.
- **The part of row 15 is proven with the HEAD walk of the lead** (`fm1head/out/`, 2026-12-25), compared with `sim3.py`:

|Comparison|Cells|Fields|
|---|---|---|
|committed file to HEAD|14|50|
|HEAD to this tree|7|41|
|committed file to this tree|19|90|

- The 7 cells are the 7 in the table above. The 12 other cells are equal on HEAD and in this tree.
- All 9 vendor depth findings are on HEAD too. Row 15 adds no Critical finding and removes none.
- The commit `dc3ae5cfb` (2026-12-07) added these findings, and its message says that nobody blessed them.
- In the 7 cells the peak force falls in 4 cells, has no figure in 2 (hard plywood), and goes up in one: flat Waterline softwood, 43.79 to 47.17 N.
- Both walks: `/home/ricky/.cache/rs_cam_lead_scratch_2026-12/feeds15/fm1b/`.

## Test results

2026-12-25, on the final tree:

|Run|Result|
|---|---|
|row 15; 15b; p13; q3; p23c; k2b; p21; rpm-only|12; 5; 3; 2; 3; 9; 1; 2 passed|
|FM1 matrix, after the bless|1 passed|
|FM1 simulation subset|**1 failed**, not blessed; red on HEAD too|
|wire pin; viz `--lib`|2 passed; 778 passed, 3 ignored|
|7 viz tests that name the feeds panel|25 passed|
|viz f216; chipverdict; command surface|2; 12; 17 passed|
|mcp; cli|43 passed; rc 0 (88 unit tests and all integration tests)|
|clippy, workspace, all targets; `cargo fmt --all -- --check`|rc 0; rc 0|

Earlier on 2026-12-25, after the last logic change, not repeated (19:22 to 19:55; after it only a code comment and tests changed in `core/src/feeds`):

|Run|Result|
|---|---|
|`test_embedded_loads_all_observations`|1 passed|
|core `--lib`|3043 passed, 9 failed, 15 ignored. 8 are red on HEAD too. The 9th was the count test: I corrected it after this run, and it is green alone|
|166 feed and `tool_load` test files|red from this stage: p13 and the matrix, both green now. Red on HEAD too: `_litmatrix_rubbing_floor_clamp`, p22f2, k6, p29_3 (2 tests), p22a, `vendor_lut_sub_1mm` (2 tests)|

`vendor_lut_sub_1mm` pins 502. HEAD reads 567 and this tree reads 651.

Not run: the core full gate, the other viz integration tests.

## Breaks

- New enum variants: `ToolSeries::ChipbreakerFinisher`, `SpindleStrategy::MatchChartUnder`, `SpindleScaleReason::RowPrintsNoRpm`.
- New JSON keys: `calculator.rpm_basis` (CLI `suggest`), `basis.rpm.basis` (MCP), `series_fallback` (band).
- `basis_text` in the viz feeds panel is gone. The core text takes its place.
- The stored flute counts of 60-000, 60-200 and 60-350 go from 2 to 3 in the wood data.

## Open points

- The 60-000 plastic rows store 2 flutes, and the catalogue prints 3. They keep HEAD, as you ruled. This is an open row.
- 60-100MW at 1/8 and 3/16 in has one flute in the catalogue. The store has 2.
- The rows of 57-200 and 56-200 are not in the store.
- Row 15c (stated ceiling with a printed rpm) and row 15d (scope) are in `QUEUE.md`.
- **Pine, 2D Adaptive, 2 flutes: 3.0 mm gives chip 0.1801, 3.175 mm gives 0.1048. The step goes the wrong way.** Cause, from the code and the band output:
  - At 3.175 mm two plain rows are printed at the size: Amana Spektra (0.0934) and Onsrud 52-200 (0.1634). Both are members of the band, and the band rule
    `lowest` takes Spektra.
  - At 3.0 mm no series of this operation brackets the size, so `size_admits` refuses both rows. The band is empty (`no_member`, `winner_outside: size`).
    Then the winner of the score serves alone. 52-200 wins (grade a, `exact`); Spektra is grade b, `derived`.
  - Point 1 (the lower chip) does not apply, because 3.0 mm is less than one printed step below the smallest size.
  - On HEAD the band is empty there too, but Spektra is the only strong candidate. So the gap is old, and the new rows show it.
  - The shipped chips include the lift for the stepover, about 1.12.
- The same gap probably explains the 1-flute 3.175 mm pine bit, 0.0524 to 0.0917: the flute count empties the band. I read this from the code; I did not test it.
- Steps of more than 10 % the wrong way between neighbour sizes: 243 on HEAD, 250 in the tree. For up-cut bits two are new: the pine case above, and
  pine Profile 12.7 to 18 mm (0.2335 to 0.1755, both 52-200 rows).
- `web/src/toolpaths/Feeds.tsx:213` has the tip "Uses the RPM of the vendor chart." for `match_chart`. It is not complete now. I did not change it.
- The GUI draws the "RPM ceiling" row only under Constant chip, or while a ceiling is set. So under Match chart the operator cannot enter a new ceiling there.
- The head text of `a_generic_tool_reads_the_standard_row_first_g_series.rs` does not name row 15.
- No check covers bit breakage. The largest chip rises are at 3 to 3.5 mm in oak and maple (factor 4.2 to 4.5).

## Annex: Profile, up-cut

`o-` is `onsrud-`, `a-` is `amana-flat-`, `plyH`/`plyS` is hard/soft plywood, `sp` is `singlepass`, `ro` is `roughing`.
All cases: `w`, `wx`, `wf` and `wz` with `_base.json` and `_7.json`, in `/home/ricky/.cache/rs_cam_lead_scratch_2026-12/feeds15/`.

|material|D|row HEAD (bit)|row now (bit)|chip|rpm|feed|plunge|s for 1 m|
|---|---|---|---|---|---|---|---|---|
|oak|2|a-hardwood-contour-3175-2f (compression, grade c)|a-hardwood-contour-3175-2f (compression, grade c)|0.0177 > 0.0177|21000 > 21000|743 > 743|240 > 240|+0.0|
|oak|3|a-hardwood-contour-3175-2f (compression, grade c)|o-hardwood-52-200-1_8-sp (plain)|0.0227 > 0.0987|21000 > 20255|952 > 3999|476 > 1999|-48.0|
|oak|3.175|a-hardwood-contour-3175-2f (compression, grade c)|o-hardwood-52-200-1_8-sp (plain)|0.0235 > 0.1016|21000 > 19685|985 > 3999|492 > 1999|-45.9|
|oak|3.5|a-hardwood-contour-3175-2f (compression, grade c)|o-hardwood-52-200-1_8-sp (plain)|0.0249 > 0.1016|21000 > 18189|1045 > 3696|522 > 1848|-41.2|
|oak|4|o-hardwood-60-100mw-3_16-finish (compression)|o-hardwood-52-200-5_32-sp (plain)|0.3072 > 0.1026|6508 > 18000|3999 > 3692|750 > 1846|+1.2|
|oak|5|o-hardwood-60-100mw-3_16-finish (compression)|o-hardwood-52-200-3_16-sp (plain)|0.3333 > 0.1270|6000 > 15748|4000 > 3999|762 > 1999|+0.0|
|oak|6|o-hardwood-60-200-1_4-finish (down-cut)|o-hardwood-52-200-1_4-sp (plain)|0.1492 > 0.1410|10610 > 14179|3165 > 3999|1347 > 1800|-4.0|
|oak|6.35|o-hardwood-60-200-1_4-finish (down-cut)|o-hardwood-52-200-1_4-sp (plain)|0.1524 > 0.1524|10026 > 13123|3055 > 3999|1273 > 1666|-4.6|
|oak|8|o-hardwood-60-200-3_8-finish (down-cut)|o-hardwood-52-200-5_16-sp (plain)|0.1664 > 0.1534|7958 > 13036|2648 > 3999|1163 > 1905|-7.7|
|oak|9.525|o-hardwood-60-200-3_8-finish (down-cut)|o-hardwood-52-200-3_8-sp (plain)|0.1777 > 0.1778|6684 > 11248|2376 > 3999|1086 > 1828|-10.2|
|oak|12|o-hardwood-60-200-1_2-finish (down-cut)|o-hardwood-52-200-1_2-sp (plain)|0.1979 > 0.1920|6000 > 10416|2375 > 3999|868 > 1508|-10.3|
|oak|12.7|o-hardwood-60-200-1_2-finish (down-cut)|o-hardwood-52-200-1_2-sp (plain)|0.2032 > 0.2032|6000 > 9842|2438 > 3999|868 > 1425|-9.6|
|oak|18|o-hardwood-60-200-3_4-finish (down-cut)|o-hardwood-52-200-3_4-sp (plain)|0.0744 > 0.0744|6000 > 6000|893 > 893|893 > 893|+0.0|
|maple|2|a-hardwood-contour-3175-2f (compression, grade c)|a-hardwood-contour-3175-2f (compression, grade c)|0.0171 > 0.0171|21000 > 21000|719 > 719|234 > 234|+0.0|
|maple|3|a-hardwood-contour-3175-2f (compression, grade c)|o-hardwood-52-200-1_8-sp (plain)|0.0219 > 0.0987|21000 > 20255|921 > 3999|460 > 1999|-50.1|
|maple|3.175|a-hardwood-contour-3175-2f (compression, grade c)|o-hardwood-52-200-1_8-sp (plain)|0.0227 > 0.1016|21000 > 19685|954 > 3999|477 > 1999|-47.9|
|maple|3.5|a-hardwood-contour-3175-2f (compression, grade c)|o-hardwood-52-200-1_8-sp (plain)|0.0241 > 0.1016|21000 > 18189|1012 > 3696|506 > 1848|-43.1|
|maple|4|o-hardwood-60-100mw-3_16-finish (compression)|o-hardwood-52-200-5_32-sp (plain)|0.3072 > 0.1026|6508 > 18000|3999 > 3692|750 > 1846|+1.2|
|maple|5|o-hardwood-60-100mw-3_16-finish (compression)|o-hardwood-52-200-3_16-sp (plain)|0.3333 > 0.1270|6000 > 15748|4000 > 3999|762 > 1999|+0.0|
|maple|6|o-hardwood-60-200-1_4-finish (down-cut)|o-hardwood-52-200-1_4-sp (plain)|0.1492 > 0.1410|10610 > 14179|3165 > 3999|1347 > 1800|-4.0|
|maple|6.35|o-hardwood-60-200-1_4-finish (down-cut)|o-hardwood-52-200-1_4-sp (plain)|0.1524 > 0.1524|10026 > 13123|3055 > 3999|1273 > 1666|-4.6|
|maple|8|o-hardwood-60-200-3_8-finish (down-cut)|o-hardwood-52-200-5_16-sp (plain)|0.1664 > 0.1534|7958 > 13036|2648 > 3999|1163 > 1905|-7.7|
|maple|9.525|o-hardwood-60-200-3_8-finish (down-cut)|o-hardwood-52-200-3_8-sp (plain)|0.1777 > 0.1778|6684 > 11248|2376 > 3999|1086 > 1828|-10.2|
|maple|12|o-hardwood-60-200-1_2-finish (down-cut)|o-hardwood-52-200-1_2-sp (plain)|0.1979 > 0.1920|6000 > 10416|2375 > 3999|868 > 1508|-10.3|
|maple|12.7|o-hardwood-60-200-1_2-finish (down-cut)|o-hardwood-52-200-1_2-sp (plain)|0.2032 > 0.2032|6000 > 9842|2438 > 3999|868 > 1425|-9.6|
|maple|18|o-hardwood-60-200-3_4-finish (down-cut)|o-hardwood-52-200-3_4-sp (plain)|0.0901 > 0.0901|6000 > 6000|1081 > 1081|1081 > 1081|+0.0|
|pine|2|o-softwood-60-100mw-1_8-finish (compression)|o-softwood-52-200-1_8-sp (plain)|0.2113 > 0.1233|9462 > 16221|3999 > 3999|311 > 311|+0.0|
|pine|3|o-softwood-60-100mw-1_8-finish (compression)|o-softwood-52-200-1_8-sp (plain)|0.2706 > 0.1605|7389 > 12457|3999 > 3999|690 > 1163|+0.0|
|pine|3.175|o-softwood-60-100mw-1_8-finish (compression)|o-softwood-52-200-1_8-sp (plain)|0.2802 > 0.1634|7137 > 12236|3999 > 3999|666 > 1142|+0.0|
|pine|3.5|o-softwood-60-100mw-1_8-finish (compression)|o-softwood-52-200-1_8-sp (plain)|0.2907 > 0.1634|6878 > 12236|3999 > 3999|677 > 1205|+0.0|
|pine|4|o-softwood-60-100mw-3_16-finish (compression)|o-softwood-52-200-5_32-sp (plain)|0.3059 > 0.1634|6537 > 12236|3999 > 3999|693 > 1297|+0.0|
|pine|5|o-softwood-60-100mw-3_16-finish (compression)|o-softwood-52-200-3_16-sp (plain)|0.3333 > 0.1634|6000 > 12236|4000 > 3999|700 > 1428|+0.0|
|pine|6|o-softwood-60-200-1_4-finish (down-cut)|o-softwood-52-200-1_4-sp (plain)|0.1371 > 0.1765|10610 > 11331|2910 > 3999|1238 > 1322|-5.6|
|pine|6.35|o-softwood-60-200-1_4-finish (down-cut)|o-softwood-52-200-1_4-sp (plain)|0.1401 > 0.1868|10026 > 10706|2809 > 3999|1170 > 1249|-6.4|
|pine|8|o-softwood-60-350-3_8-semi_finish (chipbreaker finisher)|o-softwood-52-200-5_16-sp (plain)|0.3333 > 0.1877|6000 > 10652|4000 > 3999|806 > 1431|+0.0|
|pine|9.525|o-softwood-60-350-3_8-semi_finish (chipbreaker finisher)|o-softwood-52-200-3_8-sp (plain)|0.3333 > 0.2101|6000 > 9517|4000 > 3999|896 > 1422|+0.0|
|pine|12|a-softwood-contour-12000-2f (compression, grade c)|o-softwood-52-200-1_2-sp (plain)|0.0597 > 0.2232|12000 > 8957|1434 > 3999|717 > 1192|-26.8|
|pine|12.7|o-softwood-60-200-1_2-finish (down-cut)|o-softwood-52-200-1_2-sp (plain)|0.1867 > 0.2335|6000 > 8565|2241 > 3999|798 > 1139|-11.8|
|pine|18|o-softwood-60-200-3_4-finish (down-cut)|o-softwood-52-200-3_4-sp (plain)|0.1755 > 0.1755|6000 > 6000|2106 > 2106|2106 > 2106|+0.0|
|birchply|2|o-plyH-60-100mw-1_8-finish (compression)|o-plyH-52-200-1_8-sp (plain)|0.2490 > 0.1149|8029 > 17397|3999 > 3999|227 > 227|+0.0|
|birchply|3|o-plyH-60-100mw-1_8-finish (compression)|o-plyH-52-200-1_8-sp (plain)|0.3247 > 0.1498|6158 > 13346|3999 > 3999|625 > 1355|+0.0|
|birchply|3.175|o-plyH-60-100mw-1_8-finish (compression)|o-plyH-52-200-1_8-sp (plain)|0.3302 > 0.1524|6056 > 13123|3999 > 3999|615 > 1333|+0.0|
|birchply|3.5|o-plyH-60-100mw-1_8-finish (compression)|o-plyH-52-200-1_8-sp (plain)|0.3302 > 0.1524|6056 > 13123|3999 > 3999|649 > 1406|+0.0|
|birchply|4|o-plyH-60-100mw-3_16-finish (compression)|o-plyH-52-200-5_32-sp (plain)|0.3302 > 0.1534|6056 > 13036|3999 > 3999|698 > 1503|+0.0|
|birchply|5|o-plyH-60-100mw-3_16-finish (compression)|o-plyH-52-200-3_16-sp (plain)|0.3333 > 0.1778|6000 > 11248|4000 > 3999|762 > 1428|+0.0|
|birchply|6|o-plyH-60-100mw-1_4-finish (compression)|o-plyH-52-200-1_4-sp (plain)|0.3333 > 0.1778|6000 > 11248|4000 > 3999|762 > 1428|+0.0|
|birchply|6.35|o-plyH-60-100mw-1_4-finish (compression)|o-plyH-52-200-1_4-sp (plain)|0.3333 > 0.1778|6000 > 11248|4000 > 3999|762 > 1428|+0.0|
|birchply|8|o-plyH-60-350-3_8-semi_finish (chipbreaker finisher)|o-plyH-52-200-5_16-sp (plain)|0.3333 > 0.1788|6000 > 11184|4000 > 3999|877 > 1635|+0.0|
|birchply|9.525|o-plyH-60-350-3_8-semi_finish (chipbreaker finisher)|o-plyH-52-200-3_8-sp (plain)|0.3333 > 0.2032|6000 > 9842|4000 > 3999|975 > 1600|+0.0|
|birchply|12|o-plyH-60-350-1_2-semi_finish (chipbreaker finisher)|o-plyH-52-200-1_2-sp (plain)|0.3333 > 0.2174|6000 > 9197|4000 > 3999|868 > 1331|+0.0|
|birchply|12.7|o-plyH-60-350-1_2-semi_finish (chipbreaker finisher)|o-plyH-52-200-1_2-sp (plain)|0.3333 > 0.2286|6000 > 8748|4000 > 3999|868 > 1266|+0.0|
|birchply|18|o-plyH-60-350-5_8-semi_finish (chipbreaker finisher)|o-plyH-52-200-3_4-sp (plain)|0.3333 > 0.2540|6000 > 6000|4000 > 3048|2046 > 2046|+4.7|
|softply|2|no answer|o-plyS-52-200-1_8-sp (plain)|0.1149|17397|3999|300||
|softply|3|o-plyH-60-100mw-1_8-finish (compression)|o-plyS-52-200-1_8-sp (plain)|0.3247 > 0.1498|6158 > 13346|3999 > 3999|625 > 1355|+0.0|
|softply|3.175|o-plyH-60-100mw-1_8-finish (compression)|o-plyS-52-200-1_8-sp (plain)|0.3302 > 0.1524|6056 > 13123|3999 > 3999|615 > 1333|+0.0|
|softply|3.5|o-plyS-60-100mw-3_16-finish (compression)|o-plyS-52-200-1_8-sp (plain)|0.3157 > 0.1524|6334 > 13123|3999 > 3999|678 > 1406|+0.0|
|softply|4|o-plyS-60-100mw-3_16-finish (compression)|o-plyS-52-200-5_32-sp (plain)|0.3333 > 0.1534|6000 > 13036|4000 > 3999|692 > 1503|+0.0|
|softply|5|o-plyS-60-100mw-3_16-finish (compression)|o-plyS-52-200-3_16-sp (plain)|0.3333 > 0.1778|6000 > 11248|4000 > 3999|762 > 1428|+0.0|
|softply|6|o-plyS-60-100mw-1_4-finish (compression)|o-plyS-52-200-1_4-sp (plain)|0.3333 > 0.1778|6000 > 11248|4000 > 3999|762 > 1428|+0.0|
|softply|6.35|o-plyS-60-100mw-1_4-finish (compression)|o-plyS-52-200-1_4-sp (plain)|0.3333 > 0.1778|6000 > 11248|4000 > 3999|762 > 1428|+0.0|
|softply|8|o-plyS-60-350-3_8-semi_finish (chipbreaker finisher)|o-plyS-52-200-5_16-sp (plain)|0.3333 > 0.1788|6000 > 11184|4000 > 3999|877 > 1635|+0.0|
|softply|9.525|o-plyS-60-350-3_8-semi_finish (chipbreaker finisher)|o-plyS-52-200-3_8-sp (plain)|0.3333 > 0.2032|6000 > 9842|4000 > 3999|975 > 1600|+0.0|
|softply|12|o-plyS-60-350-1_2-semi_finish (chipbreaker finisher)|o-plyS-52-200-1_2-sp (plain)|0.3333 > 0.2174|6000 > 9197|4000 > 3999|868 > 1331|+0.0|
|softply|12.7|o-plyS-60-350-1_2-semi_finish (chipbreaker finisher)|o-plyS-52-200-1_2-sp (plain)|0.3333 > 0.2286|6000 > 8748|4000 > 3999|868 > 1266|+0.0|
|softply|18|o-plyS-60-350-5_8-semi_finish (chipbreaker finisher)|o-plyS-52-200-3_4-sp (plain)|0.3333 > 0.2540|6000 > 6000|4000 > 3048|2500 > 2500|+4.7|
|mdf|2|o-mdf-60-100mw-1_8-finish (compression)|o-mdf-52-200-1_8-sp (plain)|0.2107 > 0.1149|9489 > 17397|3999 > 3999|235 > 235|+0.0|
|mdf|3|o-mdf-60-100mw-1_8-finish (compression)|o-mdf-52-200-1_8-sp (plain)|0.2741 > 0.1498|7295 > 13346|3999 > 3999|926 > 1694|+0.0|
|mdf|3.175|o-mdf-60-100mw-1_8-finish (compression)|o-mdf-52-200-1_8-sp (plain)|0.2793 > 0.1524|7158 > 13123|3999 > 3999|909 > 1666|+0.0|
|mdf|3.5|o-mdf-60-100mw-1_8-finish (compression)|o-mdf-52-200-1_8-sp (plain)|0.2793 > 0.1524|7158 > 13123|3999 > 3999|949 > 1741|+0.0|
|mdf|4|o-mdf-60-100mw-3_16-finish (compression)|o-mdf-52-200-5_32-sp (plain)|0.2793 > 0.1534|7158 > 13036|3999 > 3999|1008 > 1836|+0.0|
|mdf|5|o-mdf-60-100mw-3_16-finish (compression)|o-mdf-52-200-3_16-sp (plain)|0.2910 > 0.1778|6872 > 11248|3999 > 3999|1047 > 1714|+0.0|
|mdf|6|o-mdf-60-200-1_4-finish (down-cut)|o-mdf-52-200-1_4-sp (plain)|0.1249 > 0.1778|9019 > 11248|2253 > 3999|1126 > 1714|-11.6|
|mdf|6.35|o-mdf-60-200-1_4-finish (down-cut)|o-mdf-52-200-1_4-sp (plain)|0.1270 > 0.1778|8522 > 11248|2164 > 3999|1082 > 1714|-12.7|
|mdf|8|o-mdf-60-350-3_8-semi_finish (chipbreaker finisher)|o-mdf-52-200-5_16-sp (plain)|0.3333 > 0.1788|6000 > 11184|4000 > 3999|1278 > 1999|+0.0|
|mdf|9.525|o-mdf-60-350-3_8-semi_finish (chipbreaker finisher)|o-mdf-52-200-3_8-sp (plain)|0.3333 > 0.2032|6000 > 9842|4000 > 3999|1645 > 1999|+0.0|
|mdf|12|o-mdf-60-350-1_2-semi_finish (chipbreaker finisher)|o-mdf-52-200-1_2-sp (plain)|0.3333 > 0.2174|6000 > 9197|4000 > 3999|1463 > 1999|+0.0|
|mdf|12.7|o-mdf-60-350-1_2-semi_finish (chipbreaker finisher)|o-mdf-52-200-1_2-sp (plain)|0.3333 > 0.2286|6000 > 8748|4000 > 3999|1463 > 1999|+0.0|
|mdf|18|o-mdf-60-200-3_4-finish (down-cut)|o-mdf-52-200-3_4-sp (plain)|0.1740 > 0.2003|6000 > 6000|2088 > 2403|2088 > 2118|-3.8|
|ipe|2|o-hardwood-60-100mw-1_8-finish (compression)|o-hardwood-52-200-1_8-sp (plain)|0.1354 > 0.0493|14764 > 24000|3999 > 2364|164 > 164|+10.4|
|ipe|3|o-hardwood-60-100mw-1_8-finish (compression)|o-hardwood-52-200-1_8-sp (plain)|0.1755 > 0.0635|11394 > 21221|3999 > 2693|744 > 1346|+7.3|
|ipe|3.175|o-hardwood-60-100mw-1_8-finish (compression)|o-hardwood-52-200-1_8-sp (plain)|0.1795 > 0.0653|11137 > 20051|3999 > 2618|727 > 1309|+7.9|
|ipe|3.5|o-hardwood-60-100mw-1_8-finish (compression)|o-hardwood-52-200-1_8-sp (plain)|0.1869 > 0.0653|10698 > 18189|3999 > 2375|737 > 1187|+10.3|
|ipe|4|o-hardwood-60-100mw-3_16-finish (compression)|o-hardwood-52-200-5_32-sp (plain)|0.1975 > 0.0659|10126 > 18000|3999 > 2373|750 > 1186|+10.3|
|ipe|5|o-hardwood-60-100mw-3_16-finish (compression)|o-hardwood-52-200-3_16-sp (plain)|0.2174 > 0.0816|9198 > 18000|3999 > 2938|750 > 1469|+5.4|
|ipe|6|o-hardwood-60-200-1_4-finish (down-cut)|o-hardwood-52-200-1_4-sp (plain)|0.0959 > 0.0906|10610 > 18000|2034 > 3263|866 > 1469|-11.1|
|ipe|6.35|o-hardwood-60-200-1_4-finish (down-cut)|o-hardwood-52-200-1_4-sp (plain)|0.0979 > 0.0979|10026 > 18000|1964 > 3526|818 > 1469|-13.5|
|ipe|8|o-hardwood-60-200-3_8-finish (down-cut)|o-hardwood-52-200-5_16-sp (plain)|0.1069 > 0.0986|7958 > 18000|1702 > 3549|747 > 1691|-18.3|
|ipe|9.525|o-hardwood-60-200-3_8-finish (down-cut)|o-hardwood-52-200-3_8-sp (plain)|0.1142 > 0.1143|6684 > 17501|1527 > 3999|698 > 1829|-24.3|
|ipe|12|o-hardwood-60-200-1_2-finish (down-cut)|o-hardwood-52-200-1_2-sp (plain)|0.1272 > 0.1234|6000 > 16206|1526 > 3999|558 > 1508|-24.3|
|ipe|12.7|o-hardwood-60-200-1_2-finish (down-cut)|o-hardwood-52-200-1_2-sp (plain)|0.1306 > 0.1306|6000 > 15313|1567 > 3999|558 > 1425|-23.3|
|ipe|18|o-hardwood-60-200-3_4-finish (down-cut)|o-hardwood-52-200-3_4-sp (plain)|0.1445 > 0.1579|6000 > 6000|1734 > 1895|1479 > 1479|-2.9|

## Annex: 2D Adaptive, up-cut

|material|D|row HEAD (bit)|row now (bit)|chip|rpm|feed|plunge|s for 1 m|
|---|---|---|---|---|---|---|---|---|
|oak|2|a-hardwood-adaptive-3175-2f-spektra (plain)|o-hardwood-52-200-1_8-ro (plain)|0.0977 > 0.0860|18000 > 23251|3518 > 3999|240 > 240|-2.1|
|oak|3|a-hardwood-adaptive-3175-2f-spektra (plain)|o-hardwood-52-200-1_8-ro (plain)|0.1119 > 0.1108|17874 > 18047|3999 > 3999|1781 > 1781|+0.0|
|oak|3.175|a-hardwood-adaptive-3175-2f-spektra (plain)|o-hardwood-52-200-1_8-ro (plain)|0.1140 > 0.1140|17539 > 17539|3999 > 3999|1781 > 1781|+0.0|
|oak|3.5|a-hardwood-adaptive-3175-2f-spektra (plain)|o-hardwood-52-200-1_8-ro (plain)|0.1180 > 0.1140|16950 > 17539|3999 > 3999|1781 > 1781|+0.0|
|oak|4|a-hardwood-adaptive-3175-2f-spektra (plain)|o-hardwood-52-200-5_32-ro (plain)|0.1236 > 0.1151|16175 > 17371|3999 > 3999|1782 > 1781|+0.0|
|oak|5|a-hardwood-adaptive-6000-2f-spektra (plain)|a-hardwood-adaptive-3175-2f-spektra (plain)|0.1337 > 0.1337|14957 > 14957|3999 > 3999|1781 > 1781|+0.0|
|oak|6|a-hardwood-adaptive-6000-2f-spektra (plain)|a-hardwood-adaptive-6000-2f-spektra (plain)|0.1425 > 0.1425|14031 > 14031|3999 > 3999|1781 > 1781|+0.0|
|oak|6.35|a-hardwood-adaptive-6350-2f-spektra (plain)|a-hardwood-adaptive-6350-2f-spektra (plain)|0.1425 > 0.1425|14031 > 14031|3999 > 3999|1781 > 1781|+0.0|
|oak|8|a-hardwood-adaptive-6350-2f-spektra (plain)|o-hardwood-52-200-5_16-ro (plain)|0.1641 > 0.1721|12187 > 11615|3999 > 3999|1781 > 1698|+0.0|
|oak|9.525|o-hardwood-60-000lh-3_8-ro (rougher)|o-hardwood-52-200-3_8-ro (plain)|0.3333 > 0.1995|6000 > 10022|4000 > 3999|975 > 1629|+0.0|
|oak|12|o-hardwood-60-000lh-1_2-ro (rougher)|o-hardwood-52-200-1_2-ro (plain)|0.3333 > 0.2154|6000 > 9281|4000 > 3999|868 > 1343|+0.0|
|oak|12.7|o-hardwood-60-000lh-1_2-ro (rougher)|o-hardwood-52-200-1_2-ro (plain)|0.3333 > 0.2280|6000 > 8769|4000 > 3999|868 > 1269|+0.0|
|oak|18|o-hardwood-60-000lh-3_4-ro (rougher)|o-hardwood-52-200-3_4-ro (plain)|0.3333 > 0.2758|6000 > 6000|4000 > 3310|2162 > 2162|+3.1|
|maple|2|a-hardwood-adaptive-3175-2f-spektra (plain)|a-hardwood-adaptive-3175-2f-spektra (plain)|0.0977 > 0.0977|18000 > 18000|3518 > 3518|234 > 234|+0.0|
|maple|3|a-hardwood-adaptive-3175-2f-spektra (plain)|a-hardwood-adaptive-3175-2f-spektra (plain)|0.1119 > 0.1119|17874 > 17874|3999 > 3999|1781 > 1781|+0.0|
|maple|3.175|a-hardwood-adaptive-3175-2f-spektra (plain)|a-hardwood-adaptive-3175-2f-spektra (plain)|0.1140 > 0.1140|17539 > 17539|3999 > 3999|1781 > 1781|+0.0|
|maple|3.5|a-hardwood-adaptive-3175-2f-spektra (plain)|o-hardwood-52-200-1_8-ro (plain)|0.1180 > 0.1140|16950 > 17539|3999 > 3999|1781 > 1781|+0.0|
|maple|4|a-hardwood-adaptive-3175-2f-spektra (plain)|o-hardwood-52-200-5_32-ro (plain)|0.1236 > 0.1151|16175 > 17371|3999 > 3999|1782 > 1781|+0.0|
|maple|5|a-hardwood-adaptive-6000-2f-spektra (plain)|a-hardwood-adaptive-3175-2f-spektra (plain)|0.1337 > 0.1337|14957 > 14957|3999 > 3999|1781 > 1781|+0.0|
|maple|6|a-hardwood-adaptive-6000-2f-spektra (plain)|a-hardwood-adaptive-6000-2f-spektra (plain)|0.1425 > 0.1425|14031 > 14031|3999 > 3999|1781 > 1781|+0.0|
|maple|6.35|a-hardwood-adaptive-6350-2f-spektra (plain)|a-hardwood-adaptive-6350-2f-spektra (plain)|0.1425 > 0.1425|14031 > 14031|3999 > 3999|1781 > 1781|+0.0|
|maple|8|a-hardwood-adaptive-6350-2f-spektra (plain)|o-hardwood-52-200-5_16-ro (plain)|0.1641 > 0.1721|12187 > 11615|3999 > 3999|1781 > 1698|+0.0|
|maple|9.525|o-hardwood-60-000lh-3_8-ro (rougher)|o-hardwood-52-200-3_8-ro (plain)|0.3333 > 0.1995|6000 > 10022|4000 > 3999|975 > 1629|+0.0|
|maple|12|o-hardwood-60-000lh-1_2-ro (rougher)|o-hardwood-52-200-1_2-ro (plain)|0.3333 > 0.2154|6000 > 9281|4000 > 3999|868 > 1343|+0.0|
|maple|12.7|o-hardwood-60-000lh-1_2-ro (rougher)|o-hardwood-52-200-1_2-ro (plain)|0.3333 > 0.2280|6000 > 8769|4000 > 3999|868 > 1269|+0.0|
|maple|18|o-hardwood-60-000lh-3_4-ro (rougher)|o-hardwood-52-200-3_4-ro (plain)|0.3333 > 0.2758|6000 > 6000|4000 > 3310|2107 > 2107|+3.1|
|pine|2|a-softwood-adaptive-3175-2f-spektra (plain)|a-softwood-adaptive-3175-2f-spektra (plain)|0.0898 > 0.0898|18000 > 18000|3234 > 3234|311 > 311|+0.0|
|pine|3|a-softwood-adaptive-3175-2f-spektra (plain)|o-softwood-52-200-1_8-ro (plain)|0.1028 > 0.1801|18000 > 11100|3702 > 3999|1649 > 1036|-1.2|
|pine|3.175|a-softwood-adaptive-3175-2f-spektra (plain)|a-softwood-adaptive-3175-2f-spektra (plain)|0.1048 > 0.1048|18000 > 18000|3773 > 3773|1681 > 1681|+0.0|
|pine|3.5|a-softwood-adaptive-3175-2f-spektra (plain)|a-softwood-adaptive-3175-2f-spektra (plain)|0.1084 > 0.1084|18000 > 18000|3904 > 3904|1739 > 1739|+0.0|
|pine|4|a-softwood-adaptive-3175-2f-spektra (plain)|a-softwood-adaptive-3175-2f-spektra (plain)|0.1136 > 0.1136|17595 > 17595|3999 > 3999|1781 > 1781|+0.0|
|pine|5|a-softwood-adaptive-6000-2f-spektra (plain)|a-softwood-adaptive-3175-2f-spektra (plain)|0.1229 > 0.1229|16271 > 16271|3999 > 3999|1781 > 1781|+0.0|
|pine|6|a-softwood-adaptive-6000-2f-spektra (plain)|a-softwood-adaptive-6000-2f-spektra (plain)|0.1310 > 0.1310|15263 > 15263|3999 > 3999|1781 > 1781|+0.0|
|pine|6.35|a-softwood-adaptive-6350-2f-spektra (plain)|a-softwood-adaptive-6350-2f-spektra (plain)|0.1310 > 0.1310|15263 > 15263|3999 > 3999|1781 > 1781|+0.0|
|pine|8|o-softwood-60-000lh-3_8-ro (rougher)|o-softwood-52-200-5_16-ro (plain)|0.3333 > 0.2107|6000 > 9491|4000 > 3999|806 > 1275|+0.0|
|pine|9.525|o-softwood-60-000lh-3_8-ro (rougher)|o-softwood-52-200-3_8-ro (plain)|0.3333 > 0.2358|6000 > 8479|4000 > 3999|896 > 1267|+0.0|
|pine|12|o-softwood-60-000lh-1_2-ro (rougher)|o-softwood-52-200-1_2-ro (plain)|0.3333 > 0.2505|6000 > 7981|4000 > 3999|798 > 1062|+0.0|
|pine|12.7|o-softwood-60-000lh-1_2-ro (rougher)|o-softwood-52-200-1_2-ro (plain)|0.3333 > 0.2620|6000 > 7631|4000 > 3999|798 > 1015|+0.0|
|pine|18|o-softwood-60-000lh-5_8-ro (rougher)|o-softwood-52-200-3_4-ro (plain)|0.3333 > 0.3060|6000 > 6000|4000 > 3672|2500 > 2500|+1.3|
|birchply|2|a-plyH-adaptive-3175-2f-spektra (plain)|a-plyH-adaptive-3175-2f-spektra (plain)|0.0977 > 0.0977|18000 > 18000|3518 > 3518|227 > 227|+0.0|
|birchply|3|a-plyH-adaptive-3175-2f-spektra (plain)|a-plyH-adaptive-3175-2f-spektra (plain)|0.1119 > 0.1119|17874 > 17874|3999 > 3999|1781 > 1781|+0.0|
|birchply|3.175|a-plyH-adaptive-3175-2f-spektra (plain)|a-plyH-adaptive-3175-2f-spektra (plain)|0.1140 > 0.1140|17539 > 17539|3999 > 3999|1781 > 1781|+0.0|
|birchply|3.5|a-plyH-adaptive-3175-2f-spektra (plain)|a-plyH-adaptive-3175-2f-spektra (plain)|0.1180 > 0.1180|16950 > 16950|3999 > 3999|1781 > 1781|+0.0|
|birchply|4|a-plyH-adaptive-3175-2f-spektra (plain)|a-plyH-adaptive-3175-2f-spektra (plain)|0.1236 > 0.1236|16175 > 16175|3999 > 3999|1782 > 1782|+0.0|
|birchply|5|a-plyH-adaptive-6000-2f-spektra (plain)|a-plyH-adaptive-6000-2f-spektra (plain)|0.1337 > 0.1337|14957 > 14957|3999 > 3999|1781 > 1781|+0.0|
|birchply|6|a-plyH-adaptive-6000-2f-spektra (plain)|a-plyH-adaptive-6000-2f-spektra (plain)|0.1425 > 0.1425|14031 > 14031|3999 > 3999|1781 > 1781|+0.0|
|birchply|6.35|a-plyH-adaptive-6350-2f-spektra (plain)|a-plyH-adaptive-6350-2f-spektra (plain)|0.1425 > 0.1425|14031 > 14031|3999 > 3999|1781 > 1781|+0.0|
|birchply|8|o-plyH-60-000lh-3_8-ro (rougher)|a-plyH-adaptive-6350-2f-spektra (plain)|0.3333 > 0.1641|6000 > 12187|4000 > 3999|877 > 1781|+0.0|
|birchply|9.525|o-plyH-60-000lh-3_8-ro (rougher)|a-plyH-adaptive-6350-2f-spektra (plain)|0.3333 > 0.1825|6000 > 10956|4000 > 3999|975 > 1781|+0.0|
|birchply|12|o-plyH-60-000lh-1_2-ro (rougher)|a-plyH-adaptive-6350-2f-spektra (plain)|0.3333 > 0.2101|6000 > 9516|4000 > 3999|868 > 1377|+0.0|
|birchply|12.7|o-plyH-60-000lh-1_2-ro (rougher)|a-plyH-adaptive-6350-2f-spektra (plain)|0.3333 > 0.2175|6000 > 9193|4000 > 3999|868 > 1331|+0.0|
|birchply|18|o-plyH-60-000lh-3_4-ro (rougher)|o-plyH-60-000lh-3_4-ro (rougher)|0.3333 > 0.3333|6000 > 6000|4000 > 4000|2046 > 2046|+0.0|
|softply|2|a-plyS-adaptive-3175-2f-spektra (plain)|a-plyS-adaptive-3175-2f-spektra (plain)|0.0977 > 0.0977|18000 > 18000|3518 > 3518|300 > 300|+0.0|
|softply|3|a-plyS-adaptive-3175-2f-spektra (plain)|a-plyS-adaptive-3175-2f-spektra (plain)|0.1119 > 0.1119|17874 > 17874|3999 > 3999|1781 > 1781|+0.0|
|softply|3.175|a-plyS-adaptive-3175-2f-spektra (plain)|a-plyS-adaptive-3175-2f-spektra (plain)|0.1140 > 0.1140|17539 > 17539|3999 > 3999|1781 > 1781|+0.0|
|softply|3.5|a-plyS-adaptive-3175-2f-spektra (plain)|a-plyS-adaptive-3175-2f-spektra (plain)|0.1180 > 0.1180|16950 > 16950|3999 > 3999|1781 > 1781|+0.0|
|softply|4|a-plyS-adaptive-3175-2f-spektra (plain)|a-plyS-adaptive-3175-2f-spektra (plain)|0.1236 > 0.1236|16175 > 16175|3999 > 3999|1782 > 1782|+0.0|
|softply|5|a-plyS-adaptive-6000-2f-spektra (plain)|a-plyS-adaptive-6000-2f-spektra (plain)|0.1337 > 0.1337|14957 > 14957|3999 > 3999|1781 > 1781|+0.0|
|softply|6|a-plyS-adaptive-6000-2f-spektra (plain)|a-plyS-adaptive-6000-2f-spektra (plain)|0.1425 > 0.1425|14031 > 14031|3999 > 3999|1781 > 1781|+0.0|
|softply|6.35|a-plyS-adaptive-6350-2f-spektra (plain)|a-plyS-adaptive-6350-2f-spektra (plain)|0.1425 > 0.1425|14031 > 14031|3999 > 3999|1781 > 1781|+0.0|
|softply|8|o-plyS-60-000lh-3_8-ro (rougher)|a-plyS-adaptive-6350-2f-spektra (plain)|0.3333 > 0.1641|6000 > 12187|4000 > 3999|877 > 1781|+0.0|
|softply|9.525|o-plyS-60-000lh-3_8-ro (rougher)|a-plyS-adaptive-6350-2f-spektra (plain)|0.3333 > 0.1825|6000 > 10956|4000 > 3999|975 > 1781|+0.0|
|softply|12|o-plyS-60-000lh-1_2-ro (rougher)|a-plyS-adaptive-6350-2f-spektra (plain)|0.3333 > 0.2101|6000 > 9516|4000 > 3999|868 > 1377|+0.0|
|softply|12.7|o-plyS-60-000lh-1_2-ro (rougher)|a-plyS-adaptive-6350-2f-spektra (plain)|0.3333 > 0.2175|6000 > 9193|4000 > 3999|868 > 1331|+0.0|
|softply|18|o-plyS-60-000lh-3_4-ro (rougher)|o-plyS-60-000lh-3_4-ro (rougher)|0.3333 > 0.3333|6000 > 6000|4000 > 4000|2500 > 2500|+0.0|
|mdf|2|a-mdf-adaptive-3175-2f-spektra (plain)|a-mdf-adaptive-3175-2f-spektra (plain)|0.1256 > 0.1256|15916 > 15916|3999 > 3999|235 > 235|+0.0|
|mdf|3|a-mdf-adaptive-3175-2f-spektra (plain)|a-mdf-adaptive-3175-2f-spektra (plain)|0.1403 > 0.1403|14250 > 14250|3999 > 3999|1781 > 1781|+0.0|
|mdf|3.175|a-mdf-adaptive-3175-2f-spektra (plain)|a-mdf-adaptive-3175-2f-spektra (plain)|0.1425 > 0.1425|14031 > 14031|3999 > 3999|1781 > 1781|+0.0|
|mdf|3.5|a-mdf-adaptive-3175-2f-spektra (plain)|a-mdf-adaptive-3175-2f-spektra (plain)|0.1465 > 0.1465|13645 > 13645|3999 > 3999|1781 > 1781|+0.0|
|mdf|4|a-mdf-adaptive-3175-2f-spektra (plain)|a-mdf-adaptive-3175-2f-spektra (plain)|0.1523 > 0.1523|13133 > 13133|3999 > 3999|1781 > 1781|+0.0|
|mdf|5|a-mdf-adaptive-6000-2f-spektra (plain)|a-mdf-adaptive-6000-2f-spektra (plain)|0.1623 > 0.1623|12319 > 12319|3999 > 3999|1781 > 1781|+0.0|
|mdf|6|a-mdf-adaptive-6000-2f-spektra (plain)|a-mdf-adaptive-6000-2f-spektra (plain)|0.1710 > 0.1710|11692 > 11692|3999 > 3999|1781 > 1781|+0.0|
|mdf|6.35|a-mdf-adaptive-6350-2f-spektra (plain)|a-mdf-adaptive-6350-2f-spektra (plain)|0.1710 > 0.1710|11692 > 11692|3999 > 3999|1781 > 1781|+0.0|
|mdf|8|a-mdf-adaptive-6350-2f-spektra (plain)|a-mdf-adaptive-6350-2f-spektra (plain)|0.1969 > 0.1969|10156 > 10156|3999 > 3999|1781 > 1781|+0.0|
|mdf|9.525|o-mdf-60-000lh-3_8-ro (rougher)|a-mdf-adaptive-6350-2f-spektra (plain)|0.3333 > 0.2190|6000 > 9130|4000 > 3999|1645 > 1781|+0.0|
|mdf|12|o-mdf-60-000lh-1_2-ro (rougher)|a-mdf-adaptive-6350-2f-spektra (plain)|0.3333 > 0.2521|6000 > 7930|4000 > 3999|1463 > 1781|+0.0|
|mdf|12.7|o-mdf-60-000lh-1_2-ro (rougher)|a-mdf-adaptive-6350-2f-spektra (plain)|0.3333 > 0.2610|6000 > 7661|4000 > 3999|1463 > 1781|+0.0|
|mdf|18|o-mdf-60-000lh-3_4-ro (rougher)|o-mdf-60-000lh-3_4-ro (rougher)|0.3333 > 0.3333|6000 > 6000|4000 > 4000|2118 > 2118|+0.0|
|ipe|2|a-hardwood-adaptive-3175-2f-spektra (plain)|o-hardwood-52-200-1_8-ro (plain)|0.0628 > 0.0553|18000 > 24000|2261 > 2653|164 > 164|-3.9|
|ipe|3|a-hardwood-adaptive-3175-2f-spektra (plain)|o-hardwood-52-200-1_8-ro (plain)|0.0719 > 0.0712|18000 > 21221|2588 > 3022|1153 > 1346|-3.3|
|ipe|3.175|a-hardwood-adaptive-3175-2f-spektra (plain)|o-hardwood-52-200-1_8-ro (plain)|0.0733 > 0.0733|18000 > 20051|2638 > 2939|1175 > 1309|-2.3|
|ipe|3.5|a-hardwood-adaptive-3175-2f-spektra (plain)|o-hardwood-52-200-1_8-ro (plain)|0.0758 > 0.0733|18000 > 18189|2730 > 2666|1216 > 1187|+0.5|
|ipe|4|a-hardwood-adaptive-3175-2f-spektra (plain)|o-hardwood-52-200-5_32-ro (plain)|0.0794 > 0.0740|18000 > 18000|2860 > 2663|1274 > 1186|+1.6|
|ipe|5|a-hardwood-adaptive-6000-2f-spektra (plain)|a-hardwood-adaptive-3175-2f-spektra (plain)|0.0859 > 0.0859|18000 > 18000|3093 > 3093|1378 > 1378|+0.0|
|ipe|6|a-hardwood-adaptive-6000-2f-spektra (plain)|a-hardwood-adaptive-6000-2f-spektra (plain)|0.0916 > 0.0916|18000 > 18000|3298 > 3298|1469 > 1469|+0.0|
|ipe|6.35|a-hardwood-adaptive-6350-2f-spektra (plain)|a-hardwood-adaptive-6350-2f-spektra (plain)|0.0916 > 0.0916|18000 > 18000|3298 > 3298|1469 > 1469|+0.0|
|ipe|8|o-hardwood-60-000lh-3_8-ro (rougher)|o-hardwood-52-200-5_16-ro (plain)|0.2401 > 0.1106|7958 > 18000|3821 > 3983|747 > 1691|-0.6|
|ipe|9.525|o-hardwood-60-000lh-3_8-ro (rougher)|o-hardwood-52-200-3_8-ro (plain)|0.2564 > 0.1282|6684 > 15593|3428 > 3999|698 > 1629|-2.5|
|ipe|12|o-hardwood-60-000lh-1_2-ro (rougher)|o-hardwood-52-200-1_2-ro (plain)|0.2711 > 0.1385|6000 > 14440|3253 > 3999|558 > 1343|-3.4|
|ipe|12.7|o-hardwood-60-000lh-1_2-ro (rougher)|o-hardwood-52-200-1_2-ro (plain)|0.2748 > 0.1465|6000 > 13644|3298 > 3999|558 > 1269|-3.2|
|ipe|18|o-hardwood-60-000lh-3_4-ro (rougher)|o-hardwood-52-200-3_4-ro (plain)|0.3239 > 0.1772|6000 > 6000|3887 > 2127|1479 > 1479|+12.8|
