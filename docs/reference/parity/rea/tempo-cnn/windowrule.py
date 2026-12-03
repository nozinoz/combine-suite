"""Python reference port of the Traktor Pro 4 windowed tempo rule (analysis-key-beat-gain.md 5.3, 7.3) and a simplified transient front end (6.5, no fine-frame snap, no u shift)."""
import numpy as np, math
DT=256/22050.0
def transients(x):
    x=x.astype(np.float32)
    N=512; hop=32
    w=(0.5*(0.5-0.5*np.cos(np.arange(N)*2*np.pi/(N-1)))).astype(np.float32)
    nfine=len(x)//hop
    xp=np.concatenate([np.zeros(N-hop,np.float32),x])
    # fine frames f: window ends at 32(f+1)
    L=np.zeros((nfine//8*8, 80),np.float32)
    # only need frames at multiples of 8 (coarse) and their predecessors 8 earlier, and fine flux every frame for snap (skip snap)
    idx_f=np.arange(0,nfine//8*8,8)
    def logmag(frames):
        idx=(frames*hop)[:,None]+np.arange(N)[None,:]
        S=np.abs(np.fft.rfft(xp[idx]*w,axis=1))[:,:80]*2.0
        t=(S+1).astype(np.float32); b=t.view(np.uint32); e=((b>>23)&0xff).astype(np.int32)-127
        f=((b&np.uint32(0x7fffff))|np.uint32(0x3f800000)).view(np.float32)-1
        return ((np.float32(0.40526167)-np.float32(0.10423073)*f)*f+e*np.float32(0.30103)).astype(np.float32)
    Lc=logmag(idx_f)       # coarse-frame log spectra (every 8 fine frames)
    craw=np.zeros(len(Lc),np.float32)
    craw[1:]=np.maximum(0,Lc[1:]-Lc[:-1]).sum(1)
    coarse=np.zeros_like(craw); coarse[1:]=(craw[1:]+craw[:-1])*0.5
    nb=len(coarse)//43
    for b in range(nb):
        s=slice(b*43,(b+1)*43); coarse[s]=np.maximum(0,coarse[s]-1.25*coarse[s].sum()/43)
    coarse=coarse[:nb*43]
    T=[];W=[]
    for j in range(3,len(coarse)-3):
        c=coarse[j]
        if c>0 and c>coarse[j-3:j].max() and c>coarse[j+1:j+4].max():
            T.append((j-1)*DT); W.append(c)
    W=np.array(W); W=W/W.max()
    return np.array(T),W
WIN=352800
def gridfit(P,W,start,lag,tol=0.051):
    if start+lag>=WIN: return None
    b=2646000.0/lag
    if b*0.5>260: lag*=2
    elif b<140: lag=int(math.floor(lag*0.5))
    half=int(math.floor(lag*tol))
    grid=[start]; diffs=[0]; hits=0; wsum=0.0
    g=start+lag; cur=0; n=len(P)
    while g<WIN:
        best=lag; sel=-1
        i=cur
        while i<n:
            p=P[i]
            if g-half<p<g+half:
                d=abs(p-g)
                if d<best: best=d; sel=i
            elif g+half<p: break
            i+=1
        if sel>=0:
            grid.append(P[sel]); cur=sel; hits+=1; wsum+=W[sel]; base=P[sel]
        else:
            grid.append(g); base=g
        diffs.append(grid[-1]-grid[-2]); g=base+lag
    tempo=None
    if len(diffs)>2: tempo=2646000.0/(sum(diffs)/(len(diffs)-1))
    cov=100.0/len(grid)*hits
    return tempo,cov,wsum
def make_clusters(P):
    lags=[]
    n=len(P)
    for i in range(n):
        for j in range(i+1,min(n,i+5)):
            d=P[j]-P[i]
            if 11001<=d<55000: lags.append(d)
    seeds=[];votes=[]
    for d in lags:
        m=False
        for c,s in enumerate(seeds):
            if d*0.98748577<s<d*1.0125142: votes[c]+=1; m=True
        if not m: seeds.append(d); votes.append(1.0)
    return seeds,votes
def window_tempo(P,W,carry,lo,hi):
    seeds,votes=make_clusters(P)
    n=len(P)
    s0=P[0]+1 if n>2 else 0; s1=P[1]+1 if n>2 else 0
    if carry!=0 and votes is not None:
        lag=int(math.floor(2646000.0/carry)); mv=max(votes) if votes else 0
        for l in (lag,int(math.floor(lag*0.5)),int(math.floor(lag+lag))): seeds.append(l); votes.append(mv)
    starts=[s0,s0,s1,s1]+([1] if carry!=0 else [])
    out=0.0; bestW=0.0; bestC=0.0; first=False
    if not votes: return 0.0
    thr=max(votes)*0.5
    for lagc,v in zip(seeds,votes):
        if v<thr: continue
        if first and not (thr<v): continue
        if lagc==0: continue
        if WIN//lagc<3: 
            continue
        res=[gridfit(P,W,s,lagc) for s in starts]
        tempo=[(r[0] if r and r[0] is not None else 0.0) for r in res]
        cov=[(r[1] if r else 0.0) for r in res]; ws=[(r[2] if r else 0.0) for r in res]
        if not first:
            ic=int(np.argmax(cov)); out=tempo[ic]; first=True
            bestC=max(cov); bestW=max(ws)
        else:
            iw=int(np.argmax(ws)); mw=ws[iw]
            if bestW<mw: out=tempo[iw]; bestW=mw
            ic=int(np.argmax(cov)); mc=cov[ic]
            if mc>90 and bestC<mc and tempo[ic]<out: out=tempo[ic]; bestC=mc
    if out==0: return carry
    while out<lo: out*=2
    while out>hi: out*=0.5
    return out
def detect(T,W,dur,lo=110.0,hi=220.0):
    n=len(T); last=T[-1]
    count=int(math.floor((last-8)/0.25+1)); hop=2
    carry=0.0; tempos=[]; d0=0
    for k in range(count):
        start=hop*k; end=start+8; nxt=start+hop
        P=[];Wk=[]
        if end<last and T[d0]<end:
            idx=d0; setd=False; newd0=d0
            while idx<n and T[idx]<end:
                P.append(int(round((T[idx]-start)*44100.0))); Wk.append(W[idx])
                if (not setd) and idx+1<n and T[idx+1]>=nxt: newd0=idx; setd=True
                if n-2<=idx: break
                idx+=1
            d0=newd0
        if len(P)>=2: carry=window_tempo(P,Wk,carry,lo,hi)
        else: carry=0.0
        tempos.append(carry)
    # cluster
    used=[False]*len(tempos); cl=[]
    for i,t in enumerate(tempos):
        if used[i]: continue
        used[i]=True; mem=[t]
        for j in range(i+1,len(tempos)):
            if not used[j] and t*0.98<tempos[j]<t*1.02: used[j]=True; mem.append(tempos[j])
        cl.append((len(mem),sum(mem)/len(mem)))
    best=max(range(len(cl)),key=lambda i:(cl[i][0],-i))
    return cl[best][1],tempos,cl
