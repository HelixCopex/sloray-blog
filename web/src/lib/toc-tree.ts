import { chapterNumbers } from './toc-numbering';

export interface TocHeading { depth: number; slug: string; text: string }
export interface TocBranch extends TocHeading { number: string; children: TocBranch[] }

/** An omitted heading level attaches to the nearest preceding ancestor. */
export function chapterTree(headings: readonly TocHeading[]): TocBranch[] {
  const roots: TocBranch[] = [], ancestors: TocBranch[] = [];
  const numbers = chapterNumbers(headings);
  headings.forEach((heading, index) => {
    while (ancestors.length && ancestors.at(-1)!.depth >= heading.depth) ancestors.pop();
    const branch = { ...heading, number: numbers[index], children: [] };
    (ancestors.at(-1)?.children ?? roots).push(branch);
    ancestors.push(branch);
  });
  return roots;
}
