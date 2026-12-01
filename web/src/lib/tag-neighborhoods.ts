import type { components } from './schema';

type TagNetwork = components['schemas']['TagNetwork'];
type TagNode = components['schemas']['TagNode'];
export interface Neighborhood {
  center: TagNode;
  neighbors: { node: TagNode; affinity: number; sharedPosts: number }[];
}

/** Pick up to three neighborhoods, giving separate parts of the graph a turn. */
export function neighborhoods(network: TagNetwork): Neighborhood[] {
  const groups = new Map<string, Neighborhood>(network.nodes.map(center => [center.id, { center, neighbors: [] }]));
  for (const edge of network.edges) {
    const source = groups.get(edge.source), target = groups.get(edge.target);
    if (!source || !target) continue;
    const relation = { affinity: edge.affinity, sharedPosts: edge.shared_posts };
    source.neighbors.push({ node: target.center, ...relation });
    target.neighbors.push({ node: source.center, ...relation });
  }
  const candidates = [...groups.values()].filter(group => group.neighbors.length);
  for (const group of candidates) {
    group.neighbors.sort((a, b) => b.affinity - a.affinity || b.sharedPosts - a.sharedPosts);
    group.neighbors = group.neighbors.slice(0, 4);
  }
  const strength = (group: Neighborhood) => group.neighbors.reduce((sum, edge) => sum + edge.affinity, 0);
  candidates.sort((a, b) => strength(b) - strength(a) || b.center.post_count - a.center.post_count);
  const seen = new Set<string>(), featured: Neighborhood[] = [];
  while (featured.length < 3) {
    const next = candidates.find(group => !seen.has(group.center.id));
    if (!next) break;
    featured.push(next);
    seen.add(next.center.id);
    next.neighbors.forEach(edge => seen.add(edge.node.id));
  }
  return featured;
}
