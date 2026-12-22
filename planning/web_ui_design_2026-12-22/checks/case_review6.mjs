/* REVIEW6: the hover card is never empty (J2), the cutters in the plus menu are light (J3), and the plus button and the eye stay in reach (J1). */
export default (b) => {
  const { open, U, T, ev, click, hover, sl, size, S, frame } = b;
  // the first picture of the card: the check looks at each frame after it opens. The processor is six times slower
  const watch = `(()=>{window.EMPTY=0;window.SEEN=0;const f=()=>{const c=document.querySelector('#card.on canvas');if(c){SEEN++;const d=c.width&&c.getContext('2d').getImageData(0,0,c.width,c.height).data;let n=0;if(d)for(let i=3;i<d.length;i+=400)n+=d[i]>0;if(!n)EMPTY++}requestAnimationFrame(f)};f();return 1})()`;
  return [
    ['J2 the hover card always has a picture', async () => {
      await S('Emulation.setCPUThrottlingRate', { rate: 6 }); try { for (const [st, id] of [[{ big: true }, 6], [{ big: true }, 13], [{}, 4], [{ big: true, ws: 'sim' }, 6]]) { await open(U(st)); await ev(watch); await hover(st.ws ? `#timep .op[data-sid="${id}"]` : b.it(id)); await b.until('SEEN>8', 9000); await T(`the card of ${id}, ${JSON.stringify(st)}`, `[SEEN>8,EMPTY]`, [true, 0]); }
        await open(U({})); await b.until(`document.body.classList.contains('pics')`); await ev(watch); await hover(b.it(2)); await b.until('SEEN>3', 9000); await ev(`X.speed.k=.05;U.doX('genall');0`); await b.until('!X.run', 30000); await sl(400); await T('the card stays open during a run', `[SEEN>8,EMPTY]`, [true, 0]);
      } finally { await S('Emulation.setCPUThrottlingRate', { rate: 1 }); }
    }],
    ['J3 no black shape in the plus menu', async () => {
      const dark = `[...document.querySelectorAll('.tile svg *')].filter(e=>{const f=getComputedStyle(e).fill;return f==='rgb(0, 0, 0)'&&e.tagName!=='g'}).length`; await open(U({})); await click('.plus'); await T('rivmap100', dark, 0); await T('the menu is open', `document.querySelectorAll('.tile').length`, 25);
      await open(U({ nw: 1, ws: 'tool', del: [1, 2, 3, 4], order: [], gen: {}, res: {}, vals: {}, hist: [], ai: '', sh: { name: 'Untitled' } })); await ev(`P.doU('file','4');S.st.su.tools.push({no:1,name:'End',type:'End Mill',d:6,len:20,stick:30});S.st.ws='tool';S.emit('all');0`); await click('.plus'); await T('new project', dark, 0); await T('its menu is open', `document.querySelectorAll('.tile').length`, 25);
    }],
    ['J1 the plus button works at each width', async () => {
      for (const w of [1280, 1536, 1600, 1880, 2560]) { await size(w, 860); await open(U({ big: true, sel: 1 })); await click('#run .plus'); await T(`Add toolpath at ${w}`, `!!document.querySelector('.tile')`); await b.key('Escape'); await ev(`document.querySelector('#run').scrollLeft=1e5;0`); await sl(60); await T(`the last card is clear of it at ${w}`, `document.querySelector('.it[data-op-id="14"]').getBoundingClientRect().right<=document.querySelector('#run .plus').getBoundingClientRect().left+1`); await open(U({ big: true, ws: 'setup' })); await click('#setupp .sc>.plus'); await T(`Add setup at ${w}`, 'S.st.su.setups.length', 3); }
      await open(U({})); for (const i of [1, 2]) { await b.hover(b.it(i)); await sl(300); await T(`the eye of ${i} with the pointer on the card`, `(()=>{const e=document.querySelector('.it[data-op-id="${i}"] .eye'),r=e.getBoundingClientRect();return e.contains(document.elementFromPoint(r.x+r.width/2,r.y+r.height/2))&&getComputedStyle(e).opacity==='1'})()`); }
    }],
  ];
};
