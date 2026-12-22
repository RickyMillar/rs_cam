# Controls that are left out

Each line gives the control and the door that it needs. The desktop has each of them.

- The lines of a drawing on the surface for Project Curve: they show on the plane of the stock top.
- Bounds of an obstacle or a stock change that is off: `GET /api/setup/{id}` gives `null` for it, so it does not show.
- Check of the pins before Apply: `POST /api/pins/preview`.
- The travel range of the dust shoe: a control for `set_machine_head travel_min_mm` and `travel_max_mm`.
- Delete, rename, move and merge in the tool library and the machine library.
- The preferences of the desktop (memory limit, mouse scheme).
