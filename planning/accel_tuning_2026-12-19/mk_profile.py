import sys,re,pathlib
src=pathlib.Path.home()/'.config/rs_cam/machines/shapeoko_pro_xxl_scylla.toml'
t=src.read_text()
a=float(sys.argv[1]); jd=float(sys.argv[2]); az=a*550/1200
kin=f"""[kinematics]
acceleration_mm_s2 = {(2*a+az)/3}
acceleration_xyz_mm_s2 = [{a}, {a}, {az}]
max_rate_xyz_mm_min = [15000.0, 15000.0, 2500.0]
junction_deviation_mm = {jd}

"""
new=re.sub(r"\[kinematics\].*?(?=\[controller\])",kin,t,flags=re.S)
assert new!=t and f"junction_deviation_mm = {jd}" in new
name=f"g_a{int(a)}_j{jd}"
new=re.sub(r'^name = .*$',f'name = "{name}"',new,count=1,flags=re.M)
(pathlib.Path(sys.argv[3])/f"{name}.toml").write_text(new)
print(name)
