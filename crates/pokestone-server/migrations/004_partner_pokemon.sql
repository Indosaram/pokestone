-- Pokestone Partner Pokemon Schema (004_partner_pokemon.sql)
-- Purely cosmetic Partner Pokemon equipped per account (0 = starter class default).

ALTER TABLE accounts ADD COLUMN equipped_partner_dex_id INTEGER NOT NULL DEFAULT 0;
ALTER TABLE accounts ADD COLUMN equipped_partner_shiny INTEGER NOT NULL DEFAULT 0;
