use bbe_core::Vec3;
use std::cmp::Ordering;
use std::collections::BinaryHeap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NavBakeConfig {
    pub origin: [f32; 3],
    pub bounds_size: [f32; 3],
    pub cell_size: f32,
    pub agent_radius: f32,
    pub agent_height: f32,
    pub max_slope_deg: f32,
    pub max_climb: f32,
}

impl Default for NavBakeConfig {
    fn default() -> Self {
        Self {
            origin: [0.0, 0.0, 0.0],
            bounds_size: [32.0, 8.0, 32.0],
            cell_size: 0.5,
            agent_radius: 0.4,
            agent_height: 1.8,
            max_slope_deg: 45.0,
            max_climb: 0.4,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NavObstacleBox {
    pub center: [f32; 3],
    pub half_extents: [f32; 3],
    pub is_water: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NavMeshStats {
    pub cols: usize,
    pub rows: usize,
    pub total_cells: usize,
    pub walkable_cells: usize,
    pub coverage_pct: f32,
}

#[derive(Clone, Debug)]
pub struct NavMesh {
    pub origin: [f32; 3],
    pub bounds_min_x: f32,
    pub bounds_min_z: f32,
    pub bounds_min_y: f32,
    pub bounds_max_y: f32,
    pub cell_size: f32,
    pub max_climb: f32,
    pub cols: usize,
    pub rows: usize,
    pub heights: Vec<f32>,
    pub walkable: Vec<bool>,
    pub walkable_count: usize,
}

#[derive(Copy, Clone, PartialEq)]
struct AStarNode {
    idx: usize,
    f_score: f32,
    g_score: f32,
}

impl Eq for AStarNode {}

impl Ord for AStarNode {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .f_score
            .total_cmp(&self.f_score)
            .then_with(|| other.idx.cmp(&self.idx))
    }
}

impl PartialOrd for AStarNode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl NavMesh {
    pub fn bake<F>(
        config: NavBakeConfig,
        obstacles: &[NavObstacleBox],
        height_fn: F,
    ) -> Self
    where
        F: Fn(f32, f32) -> (f32, [f32; 3]),
    {
        let size_x = config.bounds_size[0].abs().clamp(1.0, 2048.0);
        let size_y = config.bounds_size[1].abs().clamp(1.0, 512.0);
        let size_z = config.bounds_size[2].abs().clamp(1.0, 2048.0);
        let max_dim = size_x.max(size_z);
        let min_cell_for_cap = max_dim / 512.0;
        let cell_size = config.cell_size.max(min_cell_for_cap).clamp(0.15, 8.0);
        let cols = ((size_x / cell_size).ceil() as usize).clamp(2, 512);
        let rows = ((size_z / cell_size).ceil() as usize).clamp(2, 512);

        let bounds_min_x = config.origin[0] - size_x * 0.5;
        let bounds_min_z = config.origin[2] - size_z * 0.5;
        let bounds_min_y = config.origin[1] - size_y * 0.5;
        let bounds_max_y = config.origin[1] + size_y * 0.5;

        let min_normal_y = config.max_slope_deg.clamp(1.0, 89.0).to_radians().cos();
        let radius = config.agent_radius.clamp(0.05, 4.0);
        let agent_h = config.agent_height.clamp(0.2, 8.0);
        let max_climb = config.max_climb.clamp(0.05, 4.0);

        let total = cols * rows;
        let mut heights = vec![config.origin[1]; total];
        let mut walkable = vec![false; total];
        let mut walkable_count = 0usize;

        for r in 0..rows {
            let wz = bounds_min_z + (r as f32 + 0.5) * cell_size;
            for c in 0..cols {
                let wx = bounds_min_x + (c as f32 + 0.5) * cell_size;
                let (h, nrm) = height_fn(wx, wz);
                let idx = r * cols + c;
                heights[idx] = h;

                if !h.is_finite() || h < bounds_min_y || h > bounds_max_y {
                    continue;
                }
                let n = Vec3::from_array(nrm).normalize_or_zero();
                if n.y < min_normal_y {
                    continue;
                }

                let mut blocked = false;
                for obs in obstacles {
                    let pad = if obs.is_water { 0.0 } else { radius };
                    let hx = obs.half_extents[0].abs() + pad;
                    let hz = obs.half_extents[2].abs() + pad;
                    if (wx - obs.center[0]).abs() > hx || (wz - obs.center[2]).abs() > hz {
                        continue;
                    }
                    let obs_min_y = obs.center[1] - obs.half_extents[1].abs();
                    let obs_max_y = obs.center[1] + obs.half_extents[1].abs();
                    if obs.is_water {
                        if h <= obs_max_y - 0.15 && h + agent_h >= obs_min_y {
                            blocked = true;
                            break;
                        }
                    } else if obs_min_y < h + agent_h && obs_max_y > h + max_climb * 0.5 {
                        blocked = true;
                        break;
                    }
                }
                if !blocked {
                    walkable[idx] = true;
                    walkable_count += 1;
                }
            }
        }

        Self {
            origin: config.origin,
            bounds_min_x,
            bounds_min_z,
            bounds_min_y,
            bounds_max_y,
            cell_size,
            max_climb,
            cols,
            rows,
            heights,
            walkable,
            walkable_count,
        }
    }

    pub fn stats(&self) -> NavMeshStats {
        let total = self.cols * self.rows;
        let pct = if total > 0 {
            (self.walkable_count as f32 / total as f32) * 100.0
        } else {
            0.0
        };
        NavMeshStats {
            cols: self.cols,
            rows: self.rows,
            total_cells: total,
            walkable_cells: self.walkable_count,
            coverage_pct: pct,
        }
    }

    pub fn cell_center(&self, col: usize, row: usize) -> Vec3 {
        let idx = row * self.cols + col;
        Vec3::new(
            self.bounds_min_x + (col as f32 + 0.5) * self.cell_size,
            self.heights[idx],
            self.bounds_min_z + (row as f32 + 0.5) * self.cell_size,
        )
    }

    pub fn world_to_cell(&self, pos: Vec3) -> (isize, isize) {
        let c = ((pos.x - self.bounds_min_x) / self.cell_size).floor() as isize;
        let r = ((pos.z - self.bounds_min_z) / self.cell_size).floor() as isize;
        (c, r)
    }

    pub fn is_cell_walkable(&self, col: isize, row: isize) -> bool {
        if col < 0 || row < 0 || col >= self.cols as isize || row >= self.rows as isize {
            return false;
        }
        self.walkable[(row as usize) * self.cols + (col as usize)]
    }

    pub fn is_walkable_at(&self, pos: Vec3) -> bool {
        let (c, r) = self.world_to_cell(pos);
        self.is_cell_walkable(c, r)
    }

    pub fn nearest_walkable_cell(&self, pos: Vec3, max_radius_cells: usize) -> Option<(usize, usize)> {
        if self.walkable_count == 0 {
            return None;
        }
        let (raw_c, raw_r) = self.world_to_cell(pos);
        let base_c = raw_c.clamp(0, (self.cols as isize) - 1);
        let base_r = raw_r.clamp(0, (self.rows as isize) - 1);
        if self.is_cell_walkable(base_c, base_r) {
            return Some((base_c as usize, base_r as usize));
        }

        let max_r = max_radius_cells.min(self.cols.max(self.rows)) as isize;
        let mut best: Option<((usize, usize), f32)> = None;
        for rad in 1..=max_r {
            for dr in -rad..=rad {
                for dc in -rad..=rad {
                    if dr.abs() != rad && dc.abs() != rad {
                        continue;
                    }
                    let c = base_c + dc;
                    let r = base_r + dr;
                    if self.is_cell_walkable(c, r) {
                        let pt = self.cell_center(c as usize, r as usize);
                        let d2 = Vec3::new(pt.x - pos.x, 0.0, pt.z - pos.z).length_squared();
                        if best.is_none_or(|(_, bd)| d2 < bd) {
                            best = Some(((c as usize, r as usize), d2));
                        }
                    }
                }
            }
            if let Some((cell, _)) = best {
                return Some(cell);
            }
        }
        None
    }

    pub fn closest_point(&self, pos: Vec3) -> Option<Vec3> {
        self.nearest_walkable_cell(pos, 16)
            .map(|(c, r)| self.cell_center(c, r))
    }

    fn can_step(&self, c0: usize, r0: usize, c1: usize, r1: usize) -> bool {
        let i0 = r0 * self.cols + c0;
        let i1 = r1 * self.cols + c1;
        if !self.walkable[i0] || !self.walkable[i1] {
            return false;
        }
        if (self.heights[i1] - self.heights[i0]).abs() > self.max_climb {
            return false;
        }
        if c0 != c1 && r0 != r1 {
            let side_a = r0 * self.cols + c1;
            let side_b = r1 * self.cols + c0;
            if !self.walkable[side_a] || !self.walkable[side_b] {
                return false;
            }
            if (self.heights[side_a] - self.heights[i0]).abs() > self.max_climb
                || (self.heights[side_b] - self.heights[i0]).abs() > self.max_climb
                || (self.heights[i1] - self.heights[side_a]).abs() > self.max_climb
                || (self.heights[i1] - self.heights[side_b]).abs() > self.max_climb
            {
                return false;
            }
        }
        true
    }

    fn has_line_of_sight(&self, a: (usize, usize), b: (usize, usize)) -> bool {
        let mut x0 = a.0 as isize;
        let mut y0 = a.1 as isize;
        let x1 = b.0 as isize;
        let y1 = b.1 as isize;
        let dx = (x1 - x0).abs();
        let dy = (y1 - y0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx - dy;

        loop {
            if x0 == x1 && y0 == y1 {
                return true;
            }
            let prev_c = x0 as usize;
            let prev_r = y0 as usize;
            let e2 = 2 * err;
            if e2 > -dy {
                err -= dy;
                x0 += sx;
            }
            if e2 < dx {
                err += dx;
                y0 += sy;
            }
            if x0 < 0 || y0 < 0 || x0 >= self.cols as isize || y0 >= self.rows as isize {
                return false;
            }
            if !self.can_step(prev_c, prev_r, x0 as usize, y0 as usize) {
                return false;
            }
        }
    }

    pub fn find_path(&self, start: Vec3, goal: Vec3) -> Option<Vec<Vec3>> {
        let start_cell = self.nearest_walkable_cell(start, 16)?;
        let goal_cell = self.nearest_walkable_cell(goal, 16)?;
        if start_cell == goal_cell {
            return Some(vec![self.cell_center(goal_cell.0, goal_cell.1)]);
        }

        let total = self.cols * self.rows;
        let start_idx = start_cell.1 * self.cols + start_cell.0;
        let goal_idx = goal_cell.1 * self.cols + goal_cell.0;

        let mut g_score = vec![f32::INFINITY; total];
        let mut came_from = vec![usize::MAX; total];
        let mut closed = vec![false; total];
        let mut open = BinaryHeap::new();

        g_score[start_idx] = 0.0;
        open.push(AStarNode {
            idx: start_idx,
            f_score: octile_heuristic(start_cell, goal_cell),
            g_score: 0.0,
        });

        const DIRS: [(isize, isize, f32); 8] = [
            (1, 0, 1.0),
            (-1, 0, 1.0),
            (0, 1, 1.0),
            (0, -1, 1.0),
            (1, 1, 1.414_213_5),
            (1, -1, 1.414_213_5),
            (-1, 1, 1.414_213_5),
            (-1, -1, 1.414_213_5),
        ];

        let mut found = false;
        while let Some(cur) = open.pop() {
            if cur.idx == goal_idx {
                found = true;
                break;
            }
            if closed[cur.idx] || cur.g_score > g_score[cur.idx] + 1e-5 {
                continue;
            }
            closed[cur.idx] = true;

            let cc = cur.idx % self.cols;
            let cr = cur.idx / self.cols;
            for (dc, dr, step_cost) in DIRS {
                let nc = cc as isize + dc;
                let nr = cr as isize + dr;
                if nc < 0 || nr < 0 || nc >= self.cols as isize || nr >= self.rows as isize {
                    continue;
                }
                let ncu = nc as usize;
                let nru = nr as usize;
                let nidx = nru * self.cols + ncu;
                if closed[nidx] || !self.can_step(cc, cr, ncu, nru) {
                    continue;
                }
                let height_penalty = (self.heights[nidx] - self.heights[cur.idx]).abs() * 0.25;
                let tentative_g = cur.g_score + step_cost + height_penalty;
                if tentative_g < g_score[nidx] {
                    came_from[nidx] = cur.idx;
                    g_score[nidx] = tentative_g;
                    let h = octile_heuristic((ncu, nru), goal_cell);
                    open.push(AStarNode {
                        idx: nidx,
                        f_score: tentative_g + h,
                        g_score: tentative_g,
                    });
                }
            }
        }

        if !found {
            return None;
        }

        let mut raw_cells = Vec::new();
        let mut cursor = goal_idx;
        while cursor != usize::MAX {
            raw_cells.push((cursor % self.cols, cursor / self.cols));
            if cursor == start_idx {
                break;
            }
            cursor = came_from[cursor];
        }
        raw_cells.reverse();

        let mut smoothed = Vec::with_capacity(raw_cells.len());
        let mut anchor = 0usize;
        smoothed.push(raw_cells[0]);
        while anchor + 1 < raw_cells.len() {
            let mut farthest = anchor + 1;
            let mut probe = raw_cells.len() - 1;
            while probe > anchor + 1 {
                if self.has_line_of_sight(raw_cells[anchor], raw_cells[probe]) {
                    farthest = probe;
                    break;
                }
                probe -= 1;
            }
            smoothed.push(raw_cells[farthest]);
            anchor = farthest;
        }

        Some(
            smoothed
                .into_iter()
                .map(|(c, r)| self.cell_center(c, r))
                .collect(),
        )
    }
}

fn octile_heuristic(a: (usize, usize), b: (usize, usize)) -> f32 {
    let dx = (a.0 as isize - b.0 as isize).abs() as f32;
    let dy = (a.1 as isize - b.1 as isize).abs() as f32;
    let min_d = dx.min(dy);
    let max_d = dx.max(dy);
    max_d + 0.414_213_56 * min_d
}


#[derive(Clone, Debug)]
pub struct NavAgent {
    pub node_id: u32,
    pub position: Vec3,
    pub velocity: Vec3,
    pub radius: f32,
    pub max_speed: f32,
    pub arrival_radius: f32,
    pub path: Vec<Vec3>,
    pub waypoint_idx: usize,
    pub active: bool,
}

impl NavAgent {
    pub fn remaining_distance(&self) -> f32 {
        if !self.active || self.waypoint_idx >= self.path.len() {
            return 0.0;
        }
        let mut total = (self.path[self.waypoint_idx] - self.position).length();
        for i in self.waypoint_idx..self.path.len().saturating_sub(1) {
            total += (self.path[i + 1] - self.path[i]).length();
        }
        total
    }

    pub fn is_arrived(&self) -> bool {
        !self.active || self.waypoint_idx >= self.path.len()
    }
}

#[derive(Clone, Debug, Default)]
pub struct NavCrowd {
    navmeshes: Vec<NavMesh>,
    agents: std::collections::HashMap<u32, NavAgent>,
}

impl NavCrowd {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_navmeshes(&mut self, navmeshes: Vec<NavMesh>) {
        self.navmeshes = navmeshes;
    }

    pub fn clear(&mut self) {
        self.agents.clear();
    }

    pub fn set_agent_target(
        &mut self,
        node_id: u32,
        start: Vec3,
        goal: Vec3,
        speed: f32,
        radius: f32,
    ) -> bool {
        let mut path = None;
        for nm in &self.navmeshes {
            if let Some(p) = nm.find_path(start, goal) {
                path = Some(p);
                break;
            }
        }
        let resolved_path = match path {
            Some(p) if !p.is_empty() => p,
            _ if self.navmeshes.is_empty() => vec![goal],
            _ => return false,
        };
        let waypoint_idx = if resolved_path.len() > 1
            && (resolved_path[0] - start).length_squared() < 0.25
        {
            1
        } else {
            0
        };
        self.agents.insert(
            node_id,
            NavAgent {
                node_id,
                position: start,
                velocity: Vec3::ZERO,
                radius: radius.clamp(0.15, 2.5),
                max_speed: speed.clamp(0.1, 40.0),
                arrival_radius: 0.25,
                path: resolved_path,
                waypoint_idx,
                active: true,
            },
        );
        true
    }

    pub fn stop_agent(&mut self, node_id: u32) {
        if let Some(a) = self.agents.get_mut(&node_id) {
            a.active = false;
            a.velocity = Vec3::ZERO;
        }
    }

    pub fn sync_agent_position(&mut self, node_id: u32, position: Vec3) {
        if let Some(a) = self.agents.get_mut(&node_id) {
            a.position = position;
        }
    }

    pub fn remaining_distance(&self, node_id: u32) -> f32 {
        self.agents
            .get(&node_id)
            .map(NavAgent::remaining_distance)
            .unwrap_or(0.0)
    }

    pub fn is_arrived(&self, node_id: u32) -> bool {
        self.agents
            .get(&node_id)
            .map(NavAgent::is_arrived)
            .unwrap_or(true)
    }

    pub fn agent_remaining_snapshot(&self) -> Vec<(u32, f32)> {
        self.agents
            .iter()
            .map(|(&id, a)| (id, a.remaining_distance()))
            .collect()
    }

    pub fn step(&mut self, dt: f32) -> Vec<(u32, Vec3, Option<f32>)> {
        if dt <= 0.0 || self.agents.is_empty() {
            return Vec::new();
        }
        let snapshots: Vec<(u32, Vec3, f32)> = self
            .agents
            .values()
            .filter(|a| a.active)
            .map(|a| (a.node_id, a.position, a.radius))
            .collect();

        let mut updates = Vec::new();
        for agent in self.agents.values_mut() {
            if !agent.active || agent.waypoint_idx >= agent.path.len() {
                agent.active = false;
                continue;
            }

            let target = agent.path[agent.waypoint_idx];
            let to_target = target - agent.position;
            let flat_to = Vec3::new(to_target.x, 0.0, to_target.z);
            let dist = flat_to.length();

            let is_last = agent.waypoint_idx + 1 >= agent.path.len();
            if dist <= agent.arrival_radius {
                agent.waypoint_idx += 1;
                if agent.waypoint_idx >= agent.path.len() {
                    agent.position.x = target.x;
                    agent.position.z = target.z;
                    agent.position.y = target.y;
                    agent.velocity = Vec3::ZERO;
                    agent.active = false;
                    updates.push((agent.node_id, agent.position, None));
                    continue;
                }
            }

            let cur_target = agent.path[agent.waypoint_idx];
            let cur_flat = Vec3::new(cur_target.x - agent.position.x, 0.0, cur_target.z - agent.position.z);
            let cur_dist = cur_flat.length();
            let dir = if cur_dist > 1e-5 {
                cur_flat / cur_dist
            } else {
                Vec3::ZERO
            };

            let slow_radius = if is_last {
                (agent.arrival_radius * 3.0).max(0.75)
            } else {
                0.0
            };
            let desired_speed = if slow_radius > 0.0 && cur_dist < slow_radius {
                agent.max_speed * (cur_dist / slow_radius).clamp(0.15, 1.0)
            } else {
                agent.max_speed
            };
            let mut desired_vel = dir * desired_speed;

            let mut sep = Vec3::ZERO;
            for &(other_id, other_pos, other_r) in &snapshots {
                if other_id == agent.node_id {
                    continue;
                }
                let diff = Vec3::new(
                    agent.position.x - other_pos.x,
                    0.0,
                    agent.position.z - other_pos.z,
                );
                let min_sep = agent.radius + other_r + 0.15;
                let d2 = diff.length_squared();
                if d2 < min_sep * min_sep {
                    let d = d2.sqrt();
                    let push_dir = if d > 1e-4 {
                        diff / d
                    } else {
                        let angle = (agent.node_id as f32) * 1.618;
                        Vec3::new(angle.cos(), 0.0, angle.sin())
                    };
                    let strength = ((min_sep - d) / min_sep).clamp(0.0, 1.0);
                    sep += push_dir * (strength * agent.max_speed * 1.35);
                }
            }
            desired_vel += sep;
            let flat_speed = desired_vel.length();
            if flat_speed > agent.max_speed {
                desired_vel = desired_vel * (agent.max_speed / flat_speed);
            }

            let blend = (dt * 10.0).clamp(0.0, 1.0);
            agent.velocity = agent.velocity.lerp(desired_vel, blend);
            let step_vec = agent.velocity * dt;
            agent.position.x += step_vec.x;
            agent.position.z += step_vec.z;

            let mut sampled_y = cur_target.y;
            for nm in &self.navmeshes {
                if let Some(cp) = nm.closest_point(agent.position) {
                    sampled_y = cp.y;
                    break;
                }
            }
            agent.position.y = agent.position.y + (sampled_y - agent.position.y) * (dt * 12.0).clamp(0.0, 1.0);

            let yaw_deg = if agent.velocity.length_squared() > 1e-4 {
                Some(agent.velocity.x.atan2(agent.velocity.z).to_degrees())
            } else {
                None
            };
            updates.push((agent.node_id, agent.position, yaw_deg));
        }
        updates
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_field_path_string_pulls_to_two_waypoints() {
        let cfg = NavBakeConfig {
            bounds_size: [16.0, 4.0, 16.0],
            cell_size: 1.0,
            ..Default::default()
        };
        let nav = NavMesh::bake(cfg, &[], |_, _| (0.0, [0.0, 1.0, 0.0]));
        assert_eq!(nav.stats().walkable_cells, 16 * 16);
        let path = nav
            .find_path(Vec3::new(-6.0, 0.0, -6.0), Vec3::new(6.0, 0.0, 6.0))
            .expect("path must exist");
        assert_eq!(path.len(), 2);
    }

    #[test]
    fn wall_obstacle_routes_around_cleanly() {
        let cfg = NavBakeConfig {
            bounds_size: [16.0, 4.0, 16.0],
            cell_size: 0.5,
            agent_radius: 0.4,
            ..Default::default()
        };
        let wall = NavObstacleBox {
            center: [0.0, 1.0, 0.0],
            half_extents: [0.5, 1.0, 4.0],
            is_water: false,
        };
        let nav = NavMesh::bake(cfg, &[wall], |_, _| (0.0, [0.0, 1.0, 0.0]));
        assert!(!nav.is_walkable_at(Vec3::new(0.0, 0.0, 0.0)));
        let path = nav
            .find_path(Vec3::new(-4.0, 0.0, 0.0), Vec3::new(4.0, 0.0, 0.0))
            .expect("path around wall must exist");
        assert!(path.len() >= 3);
        for pt in &path {
            assert!(nav.is_walkable_at(*pt));
        }
    }

    #[test]
    fn steep_slope_and_water_are_marked_unwalkable() {
        let cfg = NavBakeConfig {
            bounds_size: [10.0, 6.0, 10.0],
            cell_size: 0.5,
            max_slope_deg: 35.0,
            ..Default::default()
        };
        let water = NavObstacleBox {
            center: [3.0, 0.0, 0.0],
            half_extents: [1.5, 1.0, 2.0],
            is_water: true,
        };
        let nav = NavMesh::bake(cfg, &[water], |x, _| {
            if x < -2.0 {
                (0.0, [0.85, 0.52, 0.0])
            } else {
                (0.0, [0.0, 1.0, 0.0])
            }
        });
        assert!(!nav.is_walkable_at(Vec3::new(-3.0, 0.0, 0.0)));
        assert!(!nav.is_walkable_at(Vec3::new(3.0, 0.0, 0.0)));
        assert!(nav.is_walkable_at(Vec3::new(0.0, 0.0, 0.0)));
    }

    #[test]
    fn crowd_agents_navigate_around_wall_and_separate() {
        let cfg = NavBakeConfig {
            bounds_size: [16.0, 4.0, 16.0],
            cell_size: 0.5,
            agent_radius: 0.4,
            ..Default::default()
        };
        let wall = NavObstacleBox {
            center: [0.0, 1.0, 0.0],
            half_extents: [0.4, 1.0, 2.5],
            is_water: false,
        };
        let nav = NavMesh::bake(cfg, &[wall], |_, _| (0.0, [0.0, 1.0, 0.0]));
        let mut crowd = NavCrowd::new();
        crowd.set_navmeshes(vec![nav]);
        crowd.set_agent_target(1, Vec3::new(-4.0, 0.0, 0.0), Vec3::new(4.0, 0.0, 0.0), 4.0, 0.4);
        crowd.set_agent_target(2, Vec3::new(-4.0, 0.0, 0.1), Vec3::new(4.0, 0.0, 0.0), 4.0, 0.4);

        for _ in 0..240 {
            crowd.step(1.0 / 60.0);
        }
        assert!(crowd.is_arrived(1));
        assert!(crowd.remaining_distance(1) < 0.3);
    }

    #[test]
    fn wave2_navcrowd_blocks_when_wall_prevents_path() {
        // 3x1 walkable strip with middle cell blocked (wall)
        let nm = NavMesh {
            origin: [0.0, 0.0, 0.0],
            bounds_min_x: 0.0,
            bounds_min_z: 0.0,
            bounds_min_y: -1.0,
            bounds_max_y: 5.0,
            cell_size: 1.0,
            max_climb: 0.5,
            cols: 3,
            rows: 1,
            walkable: vec![true, false, true],
            heights: vec![0.0, 0.0, 0.0],
            walkable_count: 2,
        };
        let mut crowd = NavCrowd::default();
        crowd.set_navmeshes(vec![nm]);
        let ok = crowd.set_agent_target(
            1,
            Vec3::new(0.5, 0.0, 0.5),
            Vec3::new(2.5, 0.0, 0.5),
            4.0,
            0.4,
        );
        assert!(!ok, "NavCrowd must refuse unreachable goal instead of walking straight through walls");
    }
}
