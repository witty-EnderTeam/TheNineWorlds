# The Nine Worlds Modding SDK

## Overview

The Nine Worlds Modding SDK is a Rust-native framework built on top of Bevy ECS, designed to provide a conventional object-oriented experience for mod developers while retaining the underlying ECS architecture.

## Object Identification and Access

- **Stable IDs**: Every game-exposed object has a stable, globally unique identifier within its game runtime, using namespaced IDs (e.g., `nine_worlds:player`).
- **Object Retrieval**: Mods can retrieve objects using their stable IDs from a runtime-specific registry.
- **Entity Despawning**: The SDK handles entity despawning, ensuring invalid references are managed and the registry remains synchronized.
- **Raw Entity IDs**: Raw Bevy Entity IDs are never exposed as persistent public identifiers.

## Object Modification

- **Component Access**: Mods can inspect and modify exposed objects by accessing, adding, modifying, or removing components.
- **Public API Components**: The SDK clearly defines which components are part of the public API and which are internal implementation details.
- **Object Lifecycle**: The SDK provides guarantees and documentation about object lifecycle and validity.

## Method Overriding

- **Exclusive Overrides**: Each exposed object method can have only one active implementation override.
- **Conflict Detection**: Multiple mods attempting to override the same method cause a deterministic conflict error, identified by object, method, and conflicting mods.
- **Original Implementations**: The SDK defines whether original implementations can be called or restored.
- **Unknown Methods**: Behavior is defined for overriding unknown methods.

## Event Subscriptions

- **Multiple Subscribers**: Multiple mods can subscribe to the same event, and all registered subscribers execute.
- **Execution Order**: The SDK defines a deterministic execution order for event subscribers.
- **Error Handling**: Callback error handling and lifecycle/unregistration are documented.
- **Distinct Concepts**: Events and overridable methods remain distinct concepts.

## Mod Isolation and Lifecycle

- **Mod Namespaces**: Mods have unique namespaces and identities.
- **Initialization/Shutdown**: The SDK manages mod initialization and shutdown.
- **Runtime Isolation**: Mods run in isolated environments to prevent interference.
- **Dependencies**: Mods can declare dependencies on other mods.
- **Resource Ownership**: The SDK manages resource ownership and cleanup.
- **Callback Cleanup**: Registered callbacks and overrides are cleaned up when a mod unloads.
- **Error Handling**: The SDK provides error handling and logging mechanisms.

## API Stability

- **Public vs Internal API**: The SDK clearly distinguishes between public and internal APIs.
- **Versioning**: A compatibility policy is defined for versioning and breaking changes.
- **Deprecation**: A deprecation policy is in place for phasing out old APIs.
- **Breaking Changes**: Handling of breaking changes is documented.

## Architectural Principles

The SDK adheres to the following principles:

1. **Simplicity**: Prefer simplicity over unnecessary abstraction.
2. **Avoid Hypothetical Requirements**: Do not introduce architecture solely for hypothetical future requirements.
3. **ECS as Implementation Detail**: Treat ECS as an implementation detail where appropriate, prioritizing ergonomic gameplay and modding APIs.
4. **Conflict Handling**: Never silently ignore mod conflicts.
5. **Override Ownership**: Never allow ambiguous method override ownership.
6. **Explicit Errors**: Prefer explicit errors over unpredictable behavior.
7. **Runtime Isolation**: Preserve runtime isolation to prevent mod interference.
8. **Global State**: Avoid global mutable state.
9. **Internal Details**: Do not expose internal implementation details as stable public APIs.
10. **Appropriate Patterns**: Do not introduce OOP patterns where ECS is more appropriate.

## Future Work

The following features are proposed but not yet implemented:

- **MJOD SDK Mod Registry**: A registry for mods, currently stubbed with a placeholder URL.
- **Local Account System**: A system for managing local accounts, including email verification and session management.

## Mod Distribution

Mods should be distributed as `.dll` files and placed under the `distributable/mods` subdirectory of the game installation.

## Open Questions

- **Performance Impact**: What measures will be taken to minimize the performance impact of mods?
- **Security**: How will the SDK ensure mods do not compromise the game's security or stability?

## Conclusion

The Nine Worlds Modding SDK aims to provide a robust and flexible framework for mod developers, balancing the power of Bevy ECS with the ergonomics of an object-oriented API. While some features are still in development, the SDK is designed with clarity, stability, and modder empowerment in mind.