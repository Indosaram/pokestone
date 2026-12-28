import { describe, expect, it } from 'vitest';
import catalog from '../assets/cardCatalog.json';
import { cardTextToKorean } from './cardText';
import koPokemon from './koPokemon.json';

describe('Korean card catalog', () => {
  it('translates every rules text without leaving English or missing words', () => {
    const untranslated = catalog
      .map((card) => cardTextToKorean(card.text))
      .filter((text) => /[A-Za-z]|undefined/.test(text));
    expect(untranslated).toEqual([]);
  });

  it('has a Korean name for every card', () => {
    const names: Record<string, string> = koPokemon;
    expect(catalog.filter((card) => !names[card.dexId]).map((card) => card.name)).toEqual([]);
  });
});
