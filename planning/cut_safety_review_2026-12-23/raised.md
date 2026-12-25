# Raised feeds, rows 15 and 15b

All figures compare HEAD with the final form of the tree. The four grids hold 9653 distinct cases with an answer on both sides.
745 feeds go up. No raised case needs more power than is available, where the power has a figure.
The feed factor is the new feed divided by the old feed. The 39 new answers are not in this list (see the report).

## A. The chip is equal: 427 cases

Cause: the row prints no rpm. 15b keeps the chip and raises the rpm. Most old rpm values came from the surface speed.

|operations|cases|feed factor|chip factor|
|---|---|---|---|
|2D Adaptive|6|1.01 to 1.11|1.00 to 1.00|
|3D Rough|25|1.02 to 2.51|1.00 to 1.00|
|Pocket, Face, Zigzag, Trace, Bore and the raster finishes|222|1.16 to 2.86|1.00 to 1.00|
|Profile, Project curve, Steep and shallow|144|1.08 to 3.00|1.00 to 1.00|
|Waterline|30|1.01 to 3.00|1.00 to 1.00|

Largest: ipe, 1 flute, 12.7 mm, steep_shallow: 783 to 2350 mm/min, 6000 to 18000 rpm, chip 0.0653 to 0.0653.

## B. The chip is lower: 132 cases

Cause: a 52-200 row replaces a row with a higher chip, and the rpm goes up by more than the chip goes down.
In the 4 raster cases (pine 8 mm, 1 flute) an Amana row replaces a Freud row; both are plain.

|operations|cases|feed factor|chip factor|
|---|---|---|---|
|2D Adaptive|31|1.04 to 1.67|0.45 to 0.99|
|Pocket, Face, Zigzag, Trace, Bore and the raster finishes|4|1.03 to 1.03|0.45 to 0.45|
|Profile, Project curve, Steep and shallow|82|1.01 to 2.62|0.39 to 0.97|
|Waterline|15|1.01 to 2.09|0.92 to 0.97|

Largest: ipe, 2 flutes, up-cut, 12 mm, steep_shallow: 1526 to 3999 mm/min, 6000 to 16206 rpm, chip 0.1272 to 0.1234.

## C. The chip is higher: 183 cases

Cause: the plain row prints a higher chip than the row on HEAD. The 6 raster cases with factor 1.00 are a rounding of the feed.

|operations|cases|feed factor|chip factor|
|---|---|---|---|
|2D Adaptive|8|1.08 to 1.95|1.11 to 1.75|
|Pocket, Face, Zigzag, Trace, Bore and the raster finishes|6|1.70 to 1.70|1.00 to 1.00|
|Profile, Project curve, Steep and shallow|137|1.09 to 4.55|1.09 to 4.51|
|Waterline|32|1.06 to 4.55|1.07 to 4.50|

Largest: maple, 1 flute, 3 mm, steep_shallow: 460 to 2095 mm/min, 21000 to 21221 rpm, chip 0.0110 to 0.0494.

## D. Bull nose: 3 cases

Cause: a 52-200 row wins by the score and tie rule of HEAD. The lead accepted all of them on 2026-12-25.

|operations|cases|feed factor|chip factor|
|---|---|---|---|
|2D Adaptive|1|1.11 to 1.11|1.00 to 1.00|
|Profile, Project curve, Steep and shallow|2|1.11 to 4.06|1.02 to 4.32|

Largest: oak, bull nose, 3.175 mm, steep_shallow: 985 to 3999 mm/min, 21000 to 19685 rpm, chip 0.0235 to 0.1016.

## The limit that stops the rise

|limit|cases|
|---|---|
|feed ceiling of the machine|412|
|highest printed rpm|297|
|no rise by 15b (the row prints its rpm, or the record has no text)|36|

## Higher chips: 205 cases, with or without a higher feed

|size of the bit|cases|state|
|---|---|---|
|printed by the plain row|78|accepted|
|hardwood (oak, maple, ipe), not printed, 3 mm and larger|67|accepted|
|pine and MDF, not printed|51|accepted|
|bull nose, 3.175 mm Steep and shallow|3|accepted|
|rounding (ipe 6 mm, same row)|6|no real change|
