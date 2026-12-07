"""Build the operator's acceleration profile (500/500/270 mm/s^2) from the saved machine profile.

The saved profile `~/.config/rs_cam/machines/shapeoko_pro_xxl_scylla.toml` holds the machine as
it is configured (1200/1200/550). The operator runs the machine at 500/500/270 (ROADMAP section 1).
This script copies the saved profile, sets the per-axis array and the scalar (the mean of the
three axes, as the saved profile states it), and CHECKS the result by parsing it.

Trap (2026-12-06): `acceleration_xyz_mm_s2` is a multi-line TOML array. A single-line regex
missed it, and every "a500" time equalled the base profile for a day. The check below fails then.

Use: make_a500_profile.py            (writes a500_cfg/rs_cam/machines/scylla_a500_j01.toml)
Time a file: XDG_CONFIG_HOME=<this folder>/a500_cfg rs_cam_cli nc-time --machine scylla_a500_j01 <file.nc>
"""
import pathlib, re, tomllib

A500_XYZ = (500.0, 500.0, 270.0)        # operator, ROADMAP section 1
SAVED = pathlib.Path.home() / '.config/rs_cam/machines/shapeoko_pro_xxl_scylla.toml'
OUT = pathlib.Path(__file__).resolve().parent / 'a500_cfg/rs_cam/machines/scylla_a500_j01.toml'


def find_key(doc, key):
    """The value of `key` at any depth of a parsed TOML document."""
    if isinstance(doc, dict):
        if key in doc:
            return doc[key]
        for v in doc.values():
            r = find_key(v, key)
            if r is not None:
                return r
    return None


def build(text):
    array = 'acceleration_xyz_mm_s2 = [\n' + ''.join(f'    {v},\n' for v in A500_XYZ) + ']'
    text, n = re.subn(r'(?ms)^acceleration_xyz_mm_s2 = \[.*?\]', array, text, count=1)
    assert n == 1, 'the per-axis acceleration array was not found'
    mean = round(sum(A500_XYZ) / 3, 2)
    text, n = re.subn(r'(?m)^acceleration_mm_s2 = .*$', f'acceleration_mm_s2 = {mean}', text, count=1)
    assert n == 1, 'the scalar acceleration was not found'
    return text


if __name__ == '__main__':
    saved = SAVED.read_text()
    text = build(saved)
    doc = tomllib.loads(text)
    got = find_key(doc, 'acceleration_xyz_mm_s2')
    assert tuple(got) == A500_XYZ, f'the written profile holds {got}, not {A500_XYZ}'
    assert tuple(find_key(tomllib.loads(saved), 'acceleration_xyz_mm_s2')) != A500_XYZ, 'the saved profile is already a500'
    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text(text)
    print('wrote', OUT, 'acceleration', got, 'scalar', find_key(doc, 'acceleration_mm_s2'))
