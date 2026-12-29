import type { HeroClass } from '../assets/manifest';
import { t } from '../i18n';

export interface HeroPowerUiMeta {
  name: string;
  description: string;
  cost: number;
  baseDamage?: number;
}

export const HERO_POWER_META: Record<HeroClass, HeroPowerUiMeta> = {
  Esper: {
    name: t('Psybeam'),
    description: t('Deal 1 Psychic damage to any target.'),
    cost: 2,
    baseDamage: 1,
  },
  SteelRock: {
    name: t('Iron Defense'),
    description: t('Gain 2 Armor.'),
    cost: 2,
  },
  Fire: {
    name: t('Ember Shot'),
    description: t('Deal 2 Fire damage to the enemy hero.'),
    cost: 2,
    baseDamage: 2,
  },
  Electric: {
    name: t('Call Pichu'),
    description: t('Summon a 1/1 Pichu token.'),
    cost: 2,
  },
  Fairy: {
    name: t('Wish Heal'),
    description: t('Restore 2 Health to any target.'),
    cost: 2,
  },
  DarkPoison: {
    name: t('Shadow Kunai'),
    description: t('Equip a 1/2 Poison Fang weapon.'),
    cost: 2,
  },
  Water: {
    name: t('Water Totem'),
    description: t('Summon a random non-duplicate Water Totem.'),
    cost: 2,
  },
  Ghost: {
    name: t('Life Drain'),
    description: t('Draw a card and take 2 damage.'),
    cost: 2,
  },
  Grass: {
    name: t('Vine Shift'),
    description: t('+1 Attack this turn and +1 Armor.'),
    cost: 2,
  },
};
