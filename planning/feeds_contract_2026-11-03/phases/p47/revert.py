#!/usr/bin/env python3
"""P47 red proofs: revert one hunk. usage: revert.py <hunk>"""
import sys
R = '/home/ricky/personal_repos/rs_cam/crates/rs_cam_core/src/'
V = R + 'compute/validate.rs'
HUNKS = {
    # The condition reads the stored sign only (the old condition: no direction, no setup flip).
    'rule': (V, 'let into = tip_depth_into_material_mm(depth, direction, flipped);',
             'let into = tip_depth_into_material_mm(depth, ProjectDirection::FromAbove, false);'),
    # The setup context reports no flip.
    'frame': (R + 'session/eval_context.rs', '.is_some_and(SetupTransformInfo::is_z_flipped)\n    }\n\n    /// THE height context',
              '.is_some_and(|_| false)\n    }\n\n    /// THE height context'),
    # The project door passes the identity setup, not the setup of the toolpath.
    'project_door': (V, '&session.setup_context_of_toolpath(tc.id),',
                     '&SetupEvalContext::build_for_setup(session, None),'),
    # The one-toolpath door of the session passes the identity setup.
    'toolpath_door': (R + 'session/compute/toolpath_diagnostics.rs', '&self.setup_context_of_toolpath(tc.id),',
                      '&crate::session::SetupEvalContext::build_for_setup(self, None),'),
    # The finding states the old new value (the sign flip).
    'no_fix': (V, '        detail,\n        new_value: None,', '        detail,\n        new_value: Some(-depth),'),
    # The adapter gives a fix to a finding with no new value.
    'adapter': (R + 'diagnostics/adapters/from_stale_default.rs',
                '''        fix: d
            .new_value
            .map(|new_value| DiagnosticFix::ApplyStaleDefault {
                rule_id: rule_id_string(d.rule_id),
                toolpath_id: d.toolpath_id,
                new_value,
            }),''',
                '''        fix: Some(DiagnosticFix::ApplyStaleDefault {
            rule_id: rule_id_string(d.rule_id),
            toolpath_id: d.toolpath_id,
            new_value: d.new_value.unwrap_or(0.0),
        }),'''),
}
path, old, new = HUNKS[sys.argv[1]]
s = open(path).read()
assert s.count(old) == 1, (path, s.count(old))
open(path, 'w').write(s.replace(old, new))
