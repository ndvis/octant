//! Minimal zero-allocation unit quaternion (`Copy`) for 3D camera
//! orientation, tilted globe views, and cursor-locked globe surface grabs.

/// Unit quaternion `(x, y, z, w)` representing an object-to-view rotation.
#[derive(Copy, Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Quat {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

impl Quat {
    pub const IDENTITY: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 0.0,
        w: 1.0,
    };

    /// Rotation by `angle` radians about unit `axis` (right-handed).
    pub fn from_axis_angle(axis: [f32; 3], angle: f32) -> Self {
        let len = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt();
        if len < 1e-12 || !angle.is_finite() {
            return Self::IDENTITY;
        }
        let (s, c) = (angle * 0.5).sin_cos();
        let inv = s / len;
        Self {
            x: axis[0] * inv,
            y: axis[1] * inv,
            z: axis[2] * inv,
            w: c,
        }
    }

    /// Turntable rotation matching `OrbitCamera`: yaw (`rotation_y`) about +Y,
    /// then pitch (`rotation_x`) about +X.
    pub fn from_turntable(rotation_x: f32, rotation_y: f32) -> Self {
        (Self::from_axis_angle([1.0, 0.0, 0.0], rotation_x)
            * Self::from_axis_angle([0.0, 1.0, 0.0], rotation_y))
        .normalize()
    }

    /// Shortest-arc rotation mapping unit vector `from` onto unit vector `to`.
    pub fn from_two_unit_vecs(from: [f32; 3], to: [f32; 3]) -> Self {
        let d = (from[0] * to[0] + from[1] * to[1] + from[2] * to[2]).clamp(-1.0, 1.0);
        if d > 1.0 - 1e-6 {
            return Self::IDENTITY;
        }
        if d < -1.0 + 1e-6 {
            // 180-degree turn: pick an axis orthogonal to `from`.
            let ortho = if from[0].abs() < 0.9 {
                [1.0, 0.0, 0.0]
            } else {
                [0.0, 1.0, 0.0]
            };
            let axis = cross(from, ortho);
            return Self::from_axis_angle(axis, std::f32::consts::PI);
        }
        let c = cross(from, to);
        Self {
            x: c[0],
            y: c[1],
            z: c[2],
            w: 1.0 + d,
        }
        .normalize()
    }

    /// Unit-length quaternion; falls back to `IDENTITY` if degenerate.
    pub fn normalize(self) -> Self {
        let len = (self.x * self.x + self.y * self.y + self.z * self.z + self.w * self.w).sqrt();
        if len < 1e-12 || !len.is_finite() {
            return Self::IDENTITY;
        }
        let inv = 1.0 / len;
        Self {
            x: self.x * inv,
            y: self.y * inv,
            z: self.z * inv,
            w: self.w * inv,
        }
    }

    /// Orthonormal 3×3 rotation matrix rows (object space → view space).
    pub fn to_mat3_rows(self) -> [[f32; 3]; 3] {
        let (x, y, z, w) = (self.x, self.y, self.z, self.w);
        let (xx, yy, zz) = (x * x, y * y, z * z);
        let (xy, xz, yz) = (x * y, x * z, y * z);
        let (wx, wy, wz) = (w * x, w * y, w * z);
        [
            [1.0 - 2.0 * (yy + zz), 2.0 * (xy - wz), 2.0 * (xz + wy)],
            [2.0 * (xy + wz), 1.0 - 2.0 * (xx + zz), 2.0 * (yz - wx)],
            [2.0 * (xz - wy), 2.0 * (yz + wx), 1.0 - 2.0 * (xx + yy)],
        ]
    }

    /// Rotates a 3D vector by this quaternion.
    pub fn rotate_vec(self, v: [f32; 3]) -> [f32; 3] {
        let [r0, r1, r2] = self.to_mat3_rows();
        [
            r0[0] * v[0] + r0[1] * v[1] + r0[2] * v[2],
            r1[0] * v[0] + r1[1] * v[1] + r1[2] * v[2],
            r2[0] * v[0] + r2[1] * v[1] + r2[2] * v[2],
        ]
    }
}

impl std::ops::Mul for Quat {
    type Output = Self;

    fn mul(self, rhs: Self) -> Self {
        Self {
            x: self.w * rhs.x + self.x * rhs.w + self.y * rhs.z - self.z * rhs.y,
            y: self.w * rhs.y - self.x * rhs.z + self.y * rhs.w + self.z * rhs.x,
            z: self.w * rhs.z + self.x * rhs.y - self.y * rhs.x + self.z * rhs.w,
            w: self.w * rhs.w - self.x * rhs.x - self.y * rhs.y - self.z * rhs.z,
        }
    }
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[cfg(test)]
mod tests {
    use super::Quat;

    #[test]
    fn from_turntable_matches_euler_matrix_rows() {
        for (rx, ry) in [(0.0, 0.0), (0.4, -0.7), (-1.1, 2.3), (1.4, -3.0)] {
            let q = Quat::from_turntable(rx, ry);
            let rows = q.to_mat3_rows();
            let (sy, cy) = ry.sin_cos();
            let (sx, cx) = rx.sin_cos();
            let expected = [
                [cy, 0.0, sy],
                [sx * sy, cx, -sx * cy],
                [-cx * sy, sx, cx * cy],
            ];
            for r in 0..3 {
                for c in 0..3 {
                    assert!(
                        (rows[r][c] - expected[r][c]).abs() < 1e-5,
                        "mismatch at [{r}][{c}]: {} vs {}",
                        rows[r][c],
                        expected[r][c]
                    );
                }
            }
        }
    }

    #[test]
    fn from_two_unit_vecs_maps_from_to_to() {
        let a = [0.0, 0.0, 1.0];
        let b = [0.6_f32, 0.8, 0.0];
        let q = Quat::from_two_unit_vecs(a, b);
        let [r0, r1, r2] = q.to_mat3_rows();
        let out = [
            r0[0] * a[0] + r0[1] * a[1] + r0[2] * a[2],
            r1[0] * a[0] + r1[1] * a[1] + r1[2] * a[2],
            r2[0] * a[0] + r2[1] * a[1] + r2[2] * a[2],
        ];
        for i in 0..3 {
            assert!((out[i] - b[i]).abs() < 1e-5, "{out:?} vs {b:?}");
        }
    }
}
