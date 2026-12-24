//! A recruit-phase engine that can play Battlegrounds turns by itself.
//!
//! `script` compiles card text, `rules` holds the card table, `engine` applies
//! actions, `replay` checks the result against recorded games and `play` stress
//! tests it with random turns. `lobby` runs whole Duos games between the computer
//! players in `bots` and the trained one in `learn`. `timewarp` adds the shop that
//! opens twice per game and what only its cards do, and `rare` does the same for
//! one-of-a-kind cards of the normal Tavern. `growth` holds what simulated games
//! taught about every minion.
pub mod bots;
pub mod engine;
pub mod growth;
pub mod learn;
pub mod lobby;
pub mod play;
pub mod power;
pub mod practice;
pub mod rare;
pub mod replay;
pub mod rules;
pub mod script;
pub mod state;
pub mod timewarp;
pub mod versus;
