import { describe, expect, it } from 'vitest';
import catalog from '../assets/cardCatalog.json';
import { cardTextToKorean } from './cardText';
import ko from './ko.json';
import koPokemon from './koPokemon.json';

describe('Korean card catalog', () => {
  it('translates every rules text without leaving English or missing words', () => {
    const untranslated = catalog
      .map((card) => cardTextToKorean(card.text))
      .filter((text) => /[A-Za-z]|undefined/.test(text));
    expect(untranslated).toEqual([]);
  });

  it('has a Korean name for every card', () => {
    const pokemonNames: Record<string, string> = koPokemon;
    const strings: Record<string, string> = ko;
    const missing = catalog
      .filter((card) =>
        card.kind === 'Minion'
          ? !pokemonNames[card.dexId]
          : !(strings[`${card.name}##move`] ?? strings[card.name]),
      )
      .map((card) => card.name);
    expect(missing).toEqual([]);
  });
});
