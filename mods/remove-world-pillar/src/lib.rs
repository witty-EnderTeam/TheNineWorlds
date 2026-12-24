use nw_mod_api::{GameContext, IGameHostDyn, IMod, ModRef};
use stabby::boxed::Box as SBox;
use stabby::string::String as SString;

struct RemoveWorldPillar;

impl IMod for RemoveWorldPillar {
    extern "C" fn init(&mut self, context: GameContext) {
        let accepted = context.set_entity_visible(SString::from("tnw::midgard::world::world_pillar"), false);
        if !accepted {
            context.log(SString::from(
                "Could not queue world pillar removal; the mod host is unavailable.",
            ));
        }
    }

    extern "C" fn on_tick(&mut self, _dt: f32) {}

    extern "C" fn name(&self) -> SString {
        SString::from("RemoveWorldPillar")
    }
}

#[stabby::export]
extern "C" fn stabby_mod_entry() -> ModRef {
    SBox::new(RemoveWorldPillar).into()
}
