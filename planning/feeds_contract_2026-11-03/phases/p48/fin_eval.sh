#!/bin/bash
# P48: replay the finish ops of a screened variant on the cached pre-finish stock
# (snapshot s3 of p48_base.npz = after "Front 3D rough"), then report.
# usage: fin_eval.sh <tag> [op prefixes, default "Front scallop"]
S=/tmp/claude-1001/-home-ricky-personal-repos-rs-cam/ce846d39-41d4-4e44-be56-d5dd5295a423/scratchpad
cd "$(dirname "$0")"
P="${2:-Front scallop}"
python3 front.py replay_from $S/p48_base.npz s3 $S/p48/$1.nc "$P" $S/p48/$1.npz > eval_$1.txt 2>&1
python3 front.py report $S/p48/$1.npz 0 >> eval_$1.txt 2>&1
python3 ideal.py $S/p48/$1.npz s0 >> eval_$1.txt 2>&1
python3 maps.py $S/p48/$1.npz s0 map_$1.png "$1" >> eval_$1.txt 2>&1
