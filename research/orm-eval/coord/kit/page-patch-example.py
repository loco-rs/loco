p='research/orm-eval/coord/orm-status.html'
s=open(p).read()
def r(a,b):
    global s
    assert s.count(a)==1,(a[:70],s.count(a))
    s=s.replace(a,b)
r('<h1>Verify 69 is green, and the finish line now covers three more areas of Rails</h1>','<h1>Verify 71 is green, and a full verify is 40% faster</h1>')
i=s.index('<p class="lede">Verify 69 passed'); j=s.index('</p>',i)
s=s[:i]+'<p class="lede">Verify 71 passed every tier on the first run. It merged HY (the <code>explain</code> rows) and MI (migrator runtime, schema cache, the prepared-statement registry, query-log comments on transaction statements). Passing tests rose by 44 on each database, to 4,000 on SQLite and 4,156 on Postgres. Against the fixed denominator of all 8,005 in-scope Rails tests that is <b>50.0% on SQLite and 51.9% on Postgres</b>. Verify 70 measured the speed change (D258): compile-fail probes now compile once per crate instead of six times, and a verify without a rebuild takes 16 minutes instead of 27. Verify 72 is running now with five more units: AW, VI, SC, EP and MS.'+s[j:]
r('As of 8 December 2026, 05:05 UTC. Numbers are from numbered verify 69','As of 8 December 2026, 06:15 UTC. Numbers are from numbered verify 71')
r('Verify 68: 537 / 541</div></td><td class="n">≈1,140</td><td class="n">≈1,144</td>','Verify 69: ≈1,140 / 1,144</div></td><td class="n">≈1,096</td><td class="n">≈1,100</td>')
r('in the original areas, plus about 603','in the original areas at verify 69 (now 493 / 497), plus about 603')
r('<tr><td>Distance</td><td class="n">≈1,034</td><td class="n">≈1,038</td></tr>','<tr><td>Distance</td><td class="n">≈990</td><td class="n">≈994</td></tr>')
r('Over the last 14 verifies (55→69), and over 29 (40→69)</div></td><td class="n">90 · 69</td><td class="n">88 · 68</td>','Over the last 16 verifies (55→71), and over 31 (40→71)</div></td><td class="n">82 · 66</td><td class="n">80 · 64</td>')
r('<td class="n"><b>v81 · v84</b></td><td class="n"><b>v81 · v85</b></td>','<td class="n"><b>v84 · v86</b></td><td class="n"><b>v84 · v87</b></td>')
r('[69,3956,4112]];','[69,3956,4112],[70,3956,4112],[71,4000,4156]];')
r('at verify 69">`','at verify 71">`')
r('(70-16)','(72-16)')
r('x(69)}" y="${H-8}" text-anchor="middle">8 Dec','x(71)}" y="${H-8}" text-anchor="middle">8 Dec')
r('${x(69)-4}" y="${y(4112)-8}" text-anchor="end" style="fill:var(--ink);font-weight:700">4,112 / 3,956','${x(71)-4}" y="${y(4156)-8}" text-anchor="end" style="fill:var(--ink);font-weight:700">4,156 / 4,000')
r('<h2>KPIs at verify 69</h2>','<h2>KPIs at verify 71</h2>')
r('SQLite 3,956/4,493 (88.0%), Postgres 4,112/4,653 (88.4%); unchanged since verify 68 (no porting unit in verify 69). Against all 8,005 in-scope rows: 49.4% / 51.4%',
  'SQLite 4,000/4,493 (89.0%), Postgres 4,156/4,653 (89.3%); up 44 / 44 since verify 70 (HY, MI). Against all 8,005 in-scope rows: 50.0% / 51.9%')
r('  const units=[\n','  const units=[\n    ["NQ — in-memory association reads (new)","Reads Rails guarantees in memory: loaded accessors with no query, a typed read-back of a graph being built, polymorphic inverse_of.","working"],\n')
r('  const log=[\n','  const log=[\n    ["verify 71","Green on the first run. HY r2 (explain) and MI r3 (migrator runtime, schema cache, statement registry, query-log comments) merged. KPI 2 4,000 / 4,156 (+44 / +44); 50.0% / 51.9% of all 8,005 in-scope rows. Verify 72 running with AW, VI, SC, EP, MS."],\n    ["verify 70","Speed measurement only (D258): probes compile once per crate; 16 min against 27 without a rebuild. KPIs unchanged."],\n')
open(p,'w').write(s); print('ok')
