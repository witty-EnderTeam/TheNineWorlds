use nw_mod_api::{API_VERSION, GameContext, IGameHostDyn, IMod, ModRef};
use stabby::boxed::Box as SBox;
use stabby::string::String as SString;

/// Example mod implementation
struct ExampleMod {
    init_called: bool,
}

impl IMod for ExampleMod {
    extern "C" fn init(&mut self, ctx: GameContext) {
        if !self.init_called {
            ctx.log(SString::from("ExampleMod initialized!"));
            if ctx.api_version() != API_VERSION {
                ctx.log(SString::from("Host API version mismatch"));
            }
            // Spawn in the mod's own namespace.
            ctx.spawn_entity(SString::from("example_mod::entities::example_entity"));
            // Make the player model a little larger. Undone when disabled.
            ctx.set_entity_scale(SString::from("tnw::midgard::entities::player"), 1.15, 1.15, 1.15);
            self.init_called = true;
        }
    }

    extern "C" fn on_tick(&mut self, _dt: f32) {
        // Called every frame
    }

    extern "C" fn name(&self) -> SString {
        SString::from("ExampleMod")
    }
}

/// The stabby export - this is what the game loader calls to get the mod instance
#[stabby::export]
extern "C" fn stabby_mod_entry() -> ModRef {
    SBox::new(ExampleMod { init_called: false }).into()
}
