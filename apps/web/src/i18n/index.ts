import ko from './ko.json';
import koPokemon from './koPokemon.json';
import koServer from './koServer.json';
import { cardTextToKorean } from './cardText';

export type Language = 'ko' | 'en';

export const LANGUAGE_STORAGE_KEY = 'pokestone.language';

function detectLanguage(): Language {
  try {
    const saved = window.localStorage.getItem(LANGUAGE_STORAGE_KEY);
    if (saved === 'ko' || saved === 'en') return saved;
  } catch {
    // Storage can be blocked; the browser language still decides.
  }
  return navigator.language.toLowerCase().startsWith('ko') ? 'ko' : 'en';
}

/** Fixed for the lifetime of the page, so module-level constants may call `t`. */
export const language: Language = detectLanguage();
document.documentElement.lang = language;

export function setLanguage(next: Language): void {
  try {
    window.localStorage.setItem(LANGUAGE_STORAGE_KEY, next);
  } catch {
    return;
  }
  window.location.reload();
}

const koStrings: Record<string, string> = ko;
const koPokemonNames: Record<string, string> = koPokemon;
const koServerStrings: Record<string, string> = koServer;

/**
 * Translates an English source string. `{0}` placeholders take the arguments in order.
 * A `##context` suffix separates equal English words that differ in Korean.
 */
export function t(key: string, ...args: Array<string | number>): string {
  const template =
    language === 'ko' && key in koStrings ? koStrings[key] : key.replace(/##.*$/, '');
  return template.replace(/\{(\d+)\}/g, (_, index) => String(args[Number(index)]));
}

export function pokemonName(english: string, dexId: number): string {
  return language === 'ko' ? (koPokemonNames[dexId] ?? english) : english;
}

/** Translates a non-minion card name (spell, secret, weapon), preferring `##move` disambiguation keys. */
export function moveName(english: string): string {
  const moveKey = `${english}##move`;
  if (language === 'ko' && moveKey in koStrings) return koStrings[moveKey];
  return t(english);
}

export function cardText(english: string): string {
  return language === 'ko' ? cardTextToKorean(english) : english;
}

const SERVER_PATTERNS: Array<[RegExp, string]> = [
  [/^You can start as a new trainer again in (\d+)m (\d+)s\.$/, '새 트레이너는 $1분 $2초 후에 다시 시작할 수 있습니다.'],
  [/^You can start as a new trainer again in (\d+)m\.$/, '새 트레이너는 $1분 후에 다시 시작할 수 있습니다.'],
  [/^You can start as a new trainer again in (\d+)s\.$/, '새 트레이너는 $1초 후에 다시 시작할 수 있습니다.'],
  [/^Win (\d+) legitimate matches$/, '정상 대전 $1승 달성'],
  [/^Play (\d+) legitimate matches$/, '정상 대전 $1판 플레이'],
  [/^Play (\d+) matches as (.+) or (.+)$/, '$2 또는 $3 직업으로 $1판 플레이'],
  [/^Win (\d+) legitimate matches as (.+)\.$/, '$2 직업으로 정상 대전 $1승 달성.'],
  [/^(.+) Apprentice$/, '$1 수습생'],
  [/^(.+) Ace$/, '$1 에이스'],
  [/^(.+) Master$/, '$1 마스터'],
  [/^Weekly quest reroll limit reached \((\d+)\/week\)\.$/, '이번 주 퀘스트 변경 횟수($1회)를 모두 사용했습니다.'],
  [/^Daily quest reroll limit reached \((\d+)\/day\)\.$/, '오늘의 퀘스트 변경 횟수($1회)를 모두 사용했습니다.'],
  [/^Pokestone AI \((\w+)\)$/, '포케스톤 AI ($1)'],
  [/^F(\d+) (Tower \w+|Endless Apex) (\w+)$/, '$1층 $2 $3'],
  [/^Room '(.+)' does not exist\.$/, "방 '$1'을(를) 찾을 수 없습니다."],
  [/^At least (\d+) coins are required to open a pack\.$/, '팩을 열려면 골드가 $1 필요합니다.'],
  [/^not your turn/, '상대 턴입니다.'],
  [/^insufficient mana: required (\d+), available (\d+)$/, '마나가 부족합니다 (필요 $1, 보유 $2).'],
  [/^board is full/, '하수인은 7마리까지만 낼 수 있습니다.'],
  [/^invalid target/, '고를 수 없는 대상입니다.'],
  [/^no type effectiveness burst/, '타입 버스트를 모두 썼습니다.'],
  [/^F(\d+) (Tower \w+|Endless Apex) (\w+)$/, '$1층 $2 $3'],
  [/^illegal action/, '지금은 할 수 없는 행동입니다.'],
  [/^wrong deck size: expected (\d+), got (\d+)$/, '덱은 $1장이어야 합니다 (현재 $2장).'],
  [/^copy limit exceeded/, '같은 카드를 너무 많이 넣었습니다.'],
  [/^cross-class card/, '다른 직업의 카드가 들어 있습니다.'],
  [/^(insufficient owned copies|card .+ is not owned)/, '보유하지 않은 카드가 들어 있습니다.'],
];

/** Text the server sends for people: errors, quest names and AI opponents. */
export function serverText(english: string): string {
  if (language !== 'ko') return english;
  if (english in koServerStrings) return koServerStrings[english];
  for (const [pattern, korean] of SERVER_PATTERNS) {
    const match = pattern.exec(english);
    if (match) return korean.replace(/\$(\d)/g, (_, index) => t(match[Number(index)]));
  }
  return english;
}
