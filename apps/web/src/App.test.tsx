import { render, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import App from './App';

describe('App', () => {
  it('renders the Pokestone title and non-commercial badge', () => {
    render(<App />);
    expect(screen.getByText('Pokestone')).toBeTruthy();
    expect(screen.getByText('Unofficial Fan-Made Game · Non-Commercial')).toBeTruthy();
  });
});
