# Definition and Density {#sec:definition}

The probability density function (PDF) of a normal distribution with mean $\mu$ and variance $\sigma^2$, denoted $\mathcal{N}(\mu, \sigma^2)$, is given by

$$
f(x) = \frac{1}{\sqrt{2\pi\sigma^2}} \exp\!\left(-\frac{(x - \mu)^2}{2\sigma^2}\right)
$$ {#eq:pdf}

The simplest case is the standard normal distribution, obtained when $\mu = 0$ and $\sigma^2 = 1$:

$$
\varphi(z) = \frac{1}{\sqrt{2\pi}} e^{-z^2/2}
$$ {#eq:std-pdf}

As seen from @eq:pdf and @eq:std-pdf, the standard normal density attains its peak value of $(2\pi)^{-1/2}$ at $z = 0$ and has inflection points at $z = \pm 1$. @Fig:pdf plots @eq:pdf for four representative combinations of $\mu$ and $\sigma^2$.

![Probability density function of the normal distribution for selected values of $\mu$ and $\sigma^2$ (public domain, Wikimedia Commons).](figures/normal-pdf.svg){#fig:pdf width=72%}

## Cumulative Distribution Function {#sec:cdf}

The cumulative distribution function (CDF) of the standard normal distribution, denoted $\Phi$, integrates the standard density @eq:std-pdf from $-\infty$ to $x$:

$$
\Phi(x) = \frac{1}{\sqrt{2\pi}} \int_{-\infty}^{x} e^{-t^2/2}\,\mathrm{d}t = \frac{1}{2}\left[1 + \operatorname{erf}\!\left(\frac{x}{\sqrt{2}}\right)\right]
$$ {#eq:std-cdf}

For a general normal variable $X \sim \mathcal{N}(\mu, \sigma^2)$, standardizing $X$ via $Z = (X - \mu)/\sigma$ expresses the CDF in terms of @eq:std-cdf:

$$
F(x) = \Phi\!\left(\frac{x - \mu}{\sigma}\right) = \frac{1}{2}\left[1 + \operatorname{erf}\!\left(\frac{x - \mu}{\sigma\sqrt{2}}\right)\right]
$$ {#eq:cdf}

@Fig:cdf illustrates @eq:cdf for the same parameter choices shown in @fig:pdf.

![Cumulative distribution function of the normal distribution for the same parameter pairs (public domain, Wikimedia Commons).](figures/normal-cdf.svg){#fig:cdf width=72%}

## Key Properties {#sec:properties}

The normal distribution is symmetric about $\mu$, strictly positive over the real line, and uniquely characterized among continuous distributions with given mean and variance by maximizing differential entropy [@casella:2002; @wikipedia:normal]. Every cumulant beyond the variance is zero, and independent normal variables remain normal under affine transformation. In practice, approximately 68.27%, 95.45%, and 99.73% of the probability mass lies within one, two, and three standard deviations of $\mu$, respectively.
