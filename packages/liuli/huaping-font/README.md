# @liulidesign/huaping-font

Huaping Hand, a handwriting font for the words on a [Huaping](../huaping/README.md) board. Without it they are in
the system's font. It adds 4.2 MB to an app (2.7 MB compressed), so it is a package of its own.

```sh
npm install @liulidesign/huaping-font
```

Copy `node_modules/@liulidesign/huaping-font/HuapingHand.ttf` to the lxapp's `public/fonts/`.
Copy `OFL.txt` from the same package beside the font. Declare the font in `theme/index.css`.

```css
@font-face { font-family: "Huaping Hand"; src: url("../public/fonts/HuapingHand.ttf"); }
```

and name it on the board:

```tsx
<HuapingEditor fonts={{ hand: '"Huaping Hand", sans-serif' }} … />
```

It has Latin letters, all of GB 2312, the everyday characters of Big5 and kana, about 9,400 in all; the rest falls
back to the system's font.

## License

SIL Open Font License 1.1, in [OFL.txt](OFL.txt). The font is a part of
[Xiaolai](https://github.com/lxgw/kose-font) v3.126, made by `scripts/subset.mjs`.
