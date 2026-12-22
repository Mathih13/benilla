//! The engine-drawn bowstring: bow M2s have no string geometry. The reference's per-frame callback
//! (`0x611ff0`) draws a two-segment line between the `$WTT`/`$WTB` limb-tip markers, its middle
//! vertex at the HandArrow attach while the nock latch (`[+0xd58] & 0x4000`) holds, else the tip
//! midpoint. Drawn here as gizmo lines; the color and width are inferred, since the reference's
//! packed vertex color is not decoded.
//!
//! The tips are posed: `$BWP` plays BowPull (160) on the prop and `$BWR` returns it to Stand (0),
//! so the markers ride limb bones that bend through the draw.

use benilla_assets::StringAnchor;
use benilla_world::rig_anim::RigPose;
use bevy::prelude::*;

use crate::creature_anim::NockLatch;
use crate::entities::BoneAttach;

/// The HandArrow attach id (35, `0x6121b8`): the string's middle point while nocked.
const HAND_ARROW: u16 = 0x23;

/// Marks a bow prop root whose model authors the `$WTT`/`$WTB` anchors; despawned with the prop.
#[derive(Component)]
pub(crate) struct Bowstring {
    /// The unit wearing the bow, which carries the HandArrow attach and the nock latch.
    pub(crate) owner: Entity,
    /// The `$WTT` top and `$WTB` bottom anchors.
    pub(crate) top: StringAnchor,
    pub(crate) bottom: StringAnchor,
}

/// One limb tip in the world: on its posed bone when the prop flexes (`joints_root` is the prop),
/// else at its rest point in the prop's rigid frame.
fn limb_tip(end: StringAnchor, prop: &GlobalTransform, flex: Option<&RigPose>) -> Vec3 {
    flex.and_then(|p| p.posed_point(prop, end.bone, end.offset))
        .unwrap_or_else(|| prop.transform_point(end.point))
}

/// Draws every visible bow's string, tip to middle to tip, from this frame's joint frames.
fn draw_bowstrings(
    bows: Query<(
        &Bowstring,
        &GlobalTransform,
        &InheritedVisibility,
        Option<&RigPose>,
    )>,
    owners: Query<(&BoneAttach, &RigPose, Has<NockLatch>)>,
    joints: Query<&GlobalTransform>,
    mut gizmos: Gizmos,
) {
    // Inferred: the reference's packed vertex color is not decoded.
    const STRING_COLOR: Color = Color::srgb(0.12, 0.10, 0.08);
    for (bs, prop, vis, flex) in &bows {
        if !vis.get() {
            continue;
        }
        let top = limb_tip(bs.top, prop, flex);
        let bottom = limb_tip(bs.bottom, prop, flex);
        let middle = owners
            .get(bs.owner)
            .ok()
            .filter(|(_, _, latched)| *latched)
            .and_then(|(bones, pose, _)| {
                let &(bone, offset) = bones.points.get(&HAND_ARROW)?;
                pose.posed_point(joints.get(pose.joints_root).ok()?, bone, offset)
            })
            .unwrap_or_else(|| (top + bottom) / 2.0);
        gizmos.line(top, middle, STRING_COLOR);
        gizmos.line(middle, bottom, STRING_COLOR);
    }
}

/// Registers the string drawer after the palette pass, beside the other joint-frame readers.
pub(crate) struct BowstringPlugin;

impl Plugin for BowstringPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            PostUpdate,
            draw_bowstrings.in_set(benilla_world::billboard::BillboardPlace),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A bow at rest has its string on the limb tips the model authors, whether it is drawn from
    /// its pose or rigid: the shipped bows' tip bones sit out on the limbs, off the origin.
    #[test]
    fn a_resting_bows_string_ends_at_its_limb_tips() {
        use benilla_assets::{m2_url, M2Model};
        let data = benilla_formats::wow_data_or_skip!();
        let paths = [
            "Item\\ObjectComponents\\Weapon\\Bow_1H_Standard_A_01.m2",
            "Item\\ObjectComponents\\Weapon\\Bow_1H_Horde_A_01.m2",
        ];
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        benilla_assets::register_mpq_source(&mut app, &data).expect("register mpq source");
        app.add_plugins(bevy::asset::AssetPlugin::default());
        app.init_asset::<Image>()
            .init_asset::<Mesh>()
            .init_asset::<bevy::mesh::skinning::SkinnedMeshInverseBindposes>()
            .init_asset::<bevy::animation::AnimationClip>()
            .init_asset::<bevy::animation::graph::AnimationGraph>();
        benilla_assets::register_asset_loaders(&mut app);
        let server = app.world().resource::<AssetServer>().clone();
        let handles = paths.map(|p| server.load::<M2Model>(m2_url(p)));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
        while std::time::Instant::now() < deadline {
            app.update();
            let models = app.world().resource::<Assets<M2Model>>();
            if handles.iter().all(|h| models.contains(h)) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let prop = GlobalTransform::from_xyz(3.0, 2.0, 1.0);
        for (path, handle) in paths.iter().zip(&handles) {
            let models = app.world().resource::<Assets<M2Model>>();
            let m2 = models
                .get(handle)
                .unwrap_or_else(|| panic!("{path} did not load"));
            let ends = m2.string_anchors.unwrap_or_else(|| panic!("{path}: ends"));
            let pose = RigPose::new(Entity::PLACEHOLDER, &m2.skeleton);
            for end in ends {
                assert_ne!(end.point, end.offset, "{path}: a tip bone off the origin");
                let posed = limb_tip(end, &prop, Some(&pose));
                let rigid = limb_tip(end, &prop, None);
                assert!(
                    posed.distance(rigid) < 1e-4,
                    "{path}: {posed} posed, {rigid} rigid"
                );
            }
        }
    }
}
