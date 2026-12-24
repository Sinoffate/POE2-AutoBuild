//! The part of POE2 AutoBuild that has no user interface: game data, the log reader,
//! build import, and the logic that decides what to do next.
//!
//! Nothing here touches the game itself. The only thing read from it is its own log file.

pub mod backup;
pub mod bosses;
pub mod build;
pub mod character;
pub mod check;
pub mod controller;
pub mod crafting;
pub mod damage;
pub mod data;
pub mod feedback;
pub mod follow;
pub mod gear;
pub mod gem_check;
pub mod graphics;
pub mod hide;
pub mod history;
pub mod improve;
pub mod inventory;
pub mod items;
pub mod kit;
pub mod language;
pub mod log;
pub mod loot;
pub mod market;
pub mod newer;
pub mod notes;
pub mod overlay;
pub mod own_notes;
pub mod party;
pub mod passive;
pub mod planner;
pub mod pob;
pub mod prices;
pub mod proof;
pub mod ready;
pub mod report;
pub mod roster;
pub mod rotation;
pub mod route;
pub mod search;
pub mod search_text;
pub mod sources;
pub mod stack;
pub mod store;
pub mod switch;
pub mod tablet;
mod text;
pub mod tips;
pub mod tracker;
pub mod trials;
pub mod update;
pub mod warnings;
pub mod waystone;
