// Original 40 x 36 pixel poses. No raster input. Each animation has its own 1x strip.
// Run from an empty folder with Node.js and FFmpeg on PATH.
const {execFileSync} = require('node:child_process')
const palette = {
 K:'351316', C:'54232b', V:'733225', X:'9c4520', A:'df7814', B:'ffa712', Y:'ffcc28', D:'ffdf42', L:'fff189', I:'fff2bf',
 H:'fee56a', P:'ff8383', r:'7c072b', s:'aa0733', t:'da1044', u:'570e29', F:'fff7df', f:'ffd9ab', W:'fffffc', m:'eff9ff', n:'d5e8fb',o:'abcfe9',g:'f3c561', h:'ffe9a1',
 Q:'ac0737', J:'f31652', j:'ff6582', R:'ffb2a4', e:'feb53e',Z:'6c3022'
}
const rgb=Object.fromEntries(Object.entries(palette).map(([k,h])=>[k,Buffer.from(h+'ff','hex')]))
const w=40, h=36, fps=12
function render(i) {
 const f=Buffer.alloc(w*h*4)
 const special=i>=53&&i<83
 const phase = [0,1,2,3,2,1][i%6]
 const lift=[0,0,-1,-1,-1,-1,0,0,1,1,1,1][Math.floor(i/2)%12]
 const lean=special ? (i===53||i===82?1:2) : 0
 const dip= i<22||i>34 ? 0 : [0,0,1,1,2,2,2,2,1,1,1,0,0][i-22]
 const glint=i>=26&&i<=32
 const off=5-lean
 const put=(x,y,c)=>{
   const a=x+off,b=y+4+lift
   if(a<0||a>=w||b<0||b>=h||!rgb[c]) throw Error([x,y,c,i])
   rgb[c].copy(f,(b*w+a)*4)
 }
 const span=(x,k,y,c)=>{for(let j=x;j<=k;j++)put(j,y,c)}
 const stamp=(x,y,rows)=>rows.forEach((row,b)=>[...row].forEach((c,a)=>{if(c!=='.')put(x+a,y+b,c)}))
 function star(x,y,k){
   if(k<0||k>5)return
   put(x,y,'W')
   if(k>0&&k<5){put(x+1,y,'h');put(x-1,y,'h');put(x,y-1,'h');put(x,y+1,'h')}
   if(k===2||k===3){put(x,y-2,'g');put(x,y+2,'g');put(x,y-1,'W');put(x,y+1,'W')}
 }
 // Each wing folds at its root, with hand-drawn flight silhouettes.
 function wing(x0,y0,rows,mirror){
  rows.forEach(([l,r],y)=>{
    const prev=rows[y-1],next=rows[y+1]
    for(let x=l;x<=r;x++){
     const edge=x===l||x===r||!prev||!next||x<prev[0]||x>prev[1]||x<next[0]||x>next[1]
     const a=(x-l)/(r-l+1)
     const col=edge?(y===0?'h':'g'):a<0.23?'n':a>0.77?'n':(x-y===1||x-y===0)&&y>3?'n':(x+y<9?'W':'m')
     put(x0+(mirror?-x:x),y0+y,col)
    }
  })
 }
 const near=[
  [3,0,[[2,5],[1,6],[0,7],[0,8],[0,8],[0,9],[0,9],[0,10],[1,10],[1,10],[2,11],[3,11],[4,11],[5,11],[7,10]]],
  [1,2,[[2,6],[1,8],[0,9],[0,10],[0,11],[0,11],[1,12],[1,12],[2,13],[3,13],[4,13],[6,13],[8,12]]],
  [0,5,[[2,6],[1,9],[0,11],[0,12],[0,13],[1,13],[2,14],[3,14],[5,14],[8,13]]],
  [-1,8,[[3,8],[1,11],[0,13],[0,14],[1,15],[3,15],[7,14]]]
 ][phase]
 const far=[
  [24,0,[[1,4],[0,5],[0,6],[0,7],[0,8],[1,9],[1,10],[2,11],[3,11],[4,12],[5,12],[7,12],[9,11]]],
  [23,1,[[2,5],[1,6],[0,8],[0,9],[0,9],[1,10],[1,11],[2,11],[3,12],[4,12],[6,12],[8,11]]],
  [20,3,[[2,6],[1,7],[0,8],[0,9],[1,9],[1,10],[2,10],[3,10],[5,10],[6,9]]],
  [16,5,[[2,6],[1,7],[0,7],[0,8],[0,8],[1,8],[2,8],[2,8],[3,7]]]
 ][phase]
 wing(...far,true);wing(...near,false)
 if(i>=9&&i<15) star(3,3,i-9)
 if(i>=89&&i<95) star(5,4,i-89)
 // Tiny feet, striped abdomen and sting.
 stamp(4,24,['..KK..KK..KK.....KK','.KK..KK..KK.....KK.','KK..KK..KK......KK.','K...K...K.......K..'])
 stamp(0,14,[
 '.......KKKKKKKKKKKKK',
 '.....KKVVAAACCXXXVVKK',
 '....KCYBCCYYBCCYYBCCCK',
 '...KCBYBCCYYBCCYYBCCCK',
 '..KCCBYBCCDYBCCYYBCCCCK',
 '.KKCCBYBCCDYBCCYYBCCCCK',
 'KKCCCBYBCCYYBCCYYBCCCCK',
 '.KKCCBYBCCYYBCCYYBCCCCK',
 '...KCCYACCYYBCCYYBCCCCK',
 '....KCBACCBYACCBYACCCK',
 '.....KKACCCBACCCBACCK',
 '.......KKKKKKKKKKKKK'
 ])
 // Individual fur-trimmed hem positions.
 const cape=[
  ['.......KKKKKKK','.....KKtttsssrK','...KKttsssssrrK','..KttsssssrrrFK','.KssssssrrrFFfK','.KFFrrrrrFFfKK','..KKFFFFFfKK','....KKKKKK'],
  ['.......KKKKKKK','.....KKttsssssK','..KKKttssssrrrK','.KttsssssrrrFFK','.KFsssssrrFFfK','..KFFrrrFFfKK','...KKFFFfKK','.....KKKK'],
  ['.......KKKKKKK','....KKKttsssssK','.KKKttsssssrrrK','KttsssssrrrrFFK','KFFssrrrFFFFfK','.KKFFFFFfKKKK','...KKKKKK']
 ][[0,1,2,2,1,0][Math.floor(i/2)%6]]
 stamp(1,12,cape)
 // The cheek and crown dip together, retaining the full dark separator.
 const nod=i>=25&&i<32
 const dx=dip===2?1:0
 const face=(x,y,grid)=>stamp(x+dx,y+dip,grid)
 face(22,10,['...KK.','..KK..','.KK...','KK....','K.....'])
 face(10,12,[
 '.....KKKKKKK.....',
 '...KKYYDDDDYKK...',
 '..KYDDDDDDDDDYK..',
 '.KYDDDDHHHHDDDYK.',
 '.KDDDDHHHHHHDDDK.',
 'KDDDDDDHHHHHHDDDK',
 'KDDDDDDHHHHHHDDDK',
 'KDDDDDDDHHHHHDDDK',
 'KDDDDDDDDDDDDDDDK',
 '.KDDDDDDDDDDDDDK.',
 '.KYYDDDDDDDDDDYK.',
 '..KYYYYDDDDYYYYK.',
 '...KBBYYYYYYYBK..',
 '....KKBBBBBBKK...',
 '......KKKKKK.....'
 ])
 const closed=nod||i===17||i===44||i===84
 const eye=closed?['...','...','KKK']:['KKK','KK.','KK.']
 face(14,17,eye);face(21,17,eye)
 face(12,20,['PPP........PPP'])
 face(17,20,['K.K','.K.'])
 face(12,4,[
 '......K......',
 '.....KLK.....',
 'KK..KYYDK..KK',
 'KLKKYDDDYKKLK',
 'KYYKYYJYYKYDK',
 '.KYYYJjJYDYK.',
 '.KBYJQWQJYBK.',
 '.KABYQJQYBAK.',
 '..KBYDQDYBK..',
 '..KKKKKKKKK..'
 ])
 if(glint){
   face(17,9,['jWj','WWW','jWj'])
   star(18+dx,10+dip,i-26)
 }
 // The special pose raises a honeycomb sceptre, then lowers it completely.
 if(special){
  const p= i-53, rise=Math.min(8,p,29-p)
  const y=17-rise
  const x=29
  const prism=[
   '..KKK..',
   '.KLLYK.',
   'KLIYYBK',
   'KLYBBBK',
   'KYBBBAK',
   '.KBBAK.',
   '..KKK..',
   '.KYDYK.',
   '..KAK..'
  ]
  stamp(x,y,prism)
  for(let k=y+9;k<27;k++)stamp(x+2,k,['KYK'])
  stamp(x+2,27,['KBK','.K.'])
  stamp(24,22,['.....KKKKK','..KKKCCKCK','.KKKKKKKKK'])
  star(30,y+2,p-11)
 }
 return f
}
const still=[0,28,67]
const frames=Array.from({length:96},(_,i)=>render(i))
function sprites(indices,cols) {
 const result=Buffer.alloc(w*h*4*cols*Math.ceil(indices.length/cols))
 indices.forEach((num,j)=>{
  for(let row=0;row<h;row++)frames[num].copy(result,(((Math.floor(j/cols)*h+row)*cols+j%cols)*w*4),row*w*4,(row+1)*w*4)
 })
 return result
}
function encode(buffer,cols,rows,filter,file,extra=['-frames:v','1']){
  execFileSync('ffmpeg',['-hide_banner','-loglevel','error','-n','-f','rawvideo','-pixel_format','rgba','-video_size',w*cols+'x'+h*rows,'-framerate',String(fps),'-i','pipe:0','-filter_complex',filter,...extra,file],{input:buffer})
}
encode(sprites(still,3),3,1,'scale=1080:324:flags=neighbor','poses.png')
encode(sprites(frames.map((_,i)=>i),12),12,8,'format=rgba','queen-frames.png')
encode(Buffer.concat(frames),1,1,'scale=400:360:flags=neighbor,split[a][b];[a]palettegen[p];[b][p]paletteuse=dither=none','royal.gif',['-loop','0'])
