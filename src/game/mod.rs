//! A recruit-phase engine that can play Battlegrounds turns by itself.
//!
//! `script` compiles card text, `rules` holds the card table, `engine` applies
//! actions, `replay` checks the result against recorded games and `play` stress
//! tests it with random turns. `lobby` runs whole Duos games between the computer
//! players in `bots` and the trained one in `learn`.
pub mod bots;
pub mod engine;
pub mod learn;
pub mod lobby;
pub mod play;
pub mod power;
pub mod practice;
pub mod replay;
pub mod rules;
pub mod script;
pub mod state;
